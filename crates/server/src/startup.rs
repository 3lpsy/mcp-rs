use anyhow::{Context, Result, ensure};
use mcp_config::Config;
use mcp_grants::Linker;
use mcp_identity::Store;
use mcp_routes::{Access, LiteLlmGrants};
use mcp_trace_context::{Operation, operation_result};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Linkers = BTreeMap<String, Arc<dyn Linker>>;

/// Linked backends need the link key to seal the upstream credentials each grant stores.
pub async fn store(config: &Config, linked: bool) -> Result<Store> {
    let store = Store::open(&config.storage.database).await?;
    match (&config.auth.link_key_file, linked) {
        (Some(path), _) => {
            let key = mcp_config::secret(Some(path)).context("auth.link_key_file")?;
            Ok(store.with_sealer(mcp_identity::Sealer::new(&key)?))
        }
        (None, true) => {
            anyhow::bail!("a linked backend such as rustical requires auth.link_key_file")
        }
        (None, false) => Ok(store),
    }
}

pub async fn access(
    store: &Store,
    config: &Config,
    scopes: &[String],
    linkers: &Linkers,
) -> Result<Access> {
    let oidc_owner = match (&config.auth.seed_owner_subject_file, &config.auth.oidc) {
        (Some(path), Some(oidc)) => Some(mcp_identity::user_id(
            url::Url::parse(&oidc.issuer)?
                .as_str()
                .trim_end_matches('/'),
            &mcp_config::secret(Some(path))?,
        )),
        (Some(_), None) => anyhow::bail!("seed owner subject requires an OIDC issuer"),
        (None, _) => None,
    };
    let mut seed_digests = BTreeMap::new();
    let mut seeds = Vec::new();
    let mut owners = BTreeSet::new();
    let mut variables = BTreeSet::new();
    for seed in &config.auth.seeds {
        ensure!(
            seed.env.starts_with("MCP_SEED_")
                && seed.env.len() <= 100
                && seed
                    .env
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && variables.insert(&seed.env),
            "invalid or duplicate seed environment name"
        );
        let owner = match (&oidc_owner, seed.user.as_deref()) {
            (Some(id), None) => id.clone(),
            (None, Some(name))
                if config.auth.oidc.is_none()
                    && !name.is_empty()
                    && name.len() <= 128
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-. ".contains(&b)) =>
            {
                mcp_identity::service_id(name)
            }
            _ => anyhow::bail!("ambiguous or missing seed owner"),
        };
        mcp_identity::validate_scopes(&seed.scopes)?;
        // A linked backend acts as an account the user approved upstream, which a seed cannot do.
        ensure!(
            !seed.scopes.iter().any(|s| linkers.contains_key(s)),
            "seed keys cannot hold a linked backend scope; issue that key in /manage"
        );
        match std::env::var(&seed.env) {
            Ok(value) => {
                if config.backends.litellm.named_seed_grants_file.is_some() {
                    ensure!(
                        seed_digests
                            .insert(seed.label.clone(), mcp_identity::secret_hash(&value))
                            .is_none(),
                        "named LiteLLM grants require unique seed labels"
                    );
                }
                if let Some(user) = seed.user.as_deref() {
                    owners.insert((owner.clone(), user.to_owned()));
                }
                seeds.push(mcp_identity::SeedCredential::new(
                    &owner,
                    &seed.label,
                    &value,
                    &seed.scopes,
                )?);
            }
            Err(std::env::VarError::NotPresent) => {}
            Err(_) => anyhow::bail!("seed must be UTF-8"),
        }
    }
    let grants = LiteLlmGrants::read(&config.backends.litellm, &seed_digests)?;
    let seeded = async {
        store.seed_many(seeds).await?;
        for (owner, name) in owners {
            store.remember_user(&owner, &name).await?;
        }
        Ok::<_, mcp_identity::IdentityError>(())
    };
    operation_result(Operation::StartupSeeds, seeded).await?;
    Ok(Access {
        grants,
        store: store.clone(),
        resources: config
            .auth
            .oidc
            .as_ref()
            .map(|_| {
                url::Url::parse(&config.server.public_origin).map(|u| {
                    mcp_identity::ResourceRoutes::new(
                        u.origin().ascii_serialization(),
                        scopes.iter().cloned().collect(),
                    )
                })
            })
            .transpose()?,
    })
}

pub fn management(
    store: Store,
    cfg: &Config,
    scopes: Vec<String>,
    linkers: Linkers,
) -> Result<Option<mcp_handlers::App>> {
    let Some(oidc) = &cfg.auth.oidc else {
        return Ok(None);
    };
    let absolute = |p: &std::path::Path| p.is_absolute();
    ensure!(
        absolute(&oidc.client_id_file)
            && absolute(&oidc.client_secret_file)
            && absolute(&oidc.project_id_file),
        "absolute OIDC file references required"
    );
    let clients = cfg
        .auth
        .clients
        .iter()
        .map(|c| mcp_handlers::PublicClient {
            id: c.id.clone(),
            name: c.name.clone(),
            redirect_uris: c.redirect_uris.clone(),
            rotate_refresh_tokens: c.rotate_refresh_tokens,
        })
        .collect();
    let config = mcp_handlers::Config {
        public_origin: cfg.server.public_origin.clone(),
        issuer: oidc.issuer.clone(),
        client_id_file: oidc.client_id_file.clone(),
        project_id_file: oidc.project_id_file.clone(),
        client_secret_file: oidc.client_secret_file.clone(),
        operator_role: oidc.operator_role.clone(),
        clients,
        scopes,
        linkers,
    };
    mcp_handlers::App::new(store, config, cfg.rum.public()?)
        .map(Some)
        .context("management configuration")
}
