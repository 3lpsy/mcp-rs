use mcp_config::LiteLlm;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    sync::Arc,
};

type Grants = HashMap<String, HashSet<String>>;

/// Why a LiteLLM grant file cannot be used; the text names the rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum GrantFileError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

fn ensure(ok: bool, rule: &'static str) -> Result<(), GrantFileError> {
    if ok {
        Ok(())
    } else {
        Err(GrantFileError::Invalid(rule))
    }
}

#[derive(Clone, Default)]
pub struct LiteLlmGrants {
    seeds: Arc<Grants>,
    credentials: Arc<Grants>,
}

impl LiteLlmGrants {
    pub fn read(
        config: &LiteLlm,
        seed_digests: &BTreeMap<String, String>,
    ) -> Result<Self, GrantFileError> {
        if !config.enabled {
            return Ok(Self::default());
        }
        ensure(
            config.named_seed_grants_file.is_none() || config.seed_grants_file.is_none(),
            "choose one LiteLLM seed grant file",
        )?;
        let seeds = if let Some(path) = config.named_seed_grants_file.as_deref() {
            let mut grants = Grants::new();
            for (name, values) in read_map(Some(path), Subject::Name)? {
                let digest = seed_digests.get(&name).ok_or(GrantFileError::Invalid(
                    "unknown or unavailable LiteLLM grant seed",
                ))?;
                grants.insert(digest.clone(), values);
            }
            grants
        } else {
            read_map(config.seed_grants_file.as_deref(), Subject::Bearer)?
        };
        Ok(Self {
            seeds: Arc::new(seeds),
            credentials: Arc::new(read_map(
                config.credential_grants_file.as_deref(),
                Subject::Credential,
            )?),
        })
    }

    pub fn for_credential(&self, key: &str, id: &str) -> HashSet<String> {
        if let Some(hashes) = self.credentials.get(id) {
            return hashes.clone();
        }
        self.seeds
            .get(&mcp_identity::secret_hash(key))
            .cloned()
            .unwrap_or_default()
    }
}

enum Subject {
    Bearer,
    Name,
    Credential,
}

fn read_map(path: Option<&Path>, subject: Subject) -> Result<Grants, GrantFileError> {
    let Some(path) = path else {
        return Ok(Grants::new());
    };
    ensure(path.is_absolute(), "LiteLLM grant file must be absolute")?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(512 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure(
        bytes.len() <= 512 * 1024,
        "LiteLLM grant file exceeds limit",
    )?;
    let input: Grants = serde_json::from_slice(&bytes)
        .map_err(|_| GrantFileError::Invalid("invalid LiteLLM grant file"))?;
    let mut output = Grants::new();
    let hex = |v: &str| {
        v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    for (id, values) in input {
        ensure(
            !id.is_empty()
                && id.len() <= 4096
                && !id.chars().any(char::is_control)
                && (!matches!(subject, Subject::Credential) || (id.len() == 32 && hex(&id))),
            "invalid credential in LiteLLM grant file",
        )?;
        ensure(
            values.iter().all(|v| v.len() == 64 && hex(v)),
            "invalid upstream grant in LiteLLM grant file",
        )?;
        output.insert(
            if matches!(subject, Subject::Bearer) {
                mcp_identity::secret_hash(&id)
            } else {
                id
            },
            values,
        );
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use crate::litellm_grants::LiteLlmGrants;
    use mcp_config::LiteLlm;
    use std::{collections::HashSet, fs};

    #[test]
    fn named_grants_follow_only_the_current_seed_secret() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("grants.json");
        let hash = "a".repeat(64);
        fs::write(&file, serde_json::json!({"agent": [hash]}).to_string()).unwrap();
        let config = LiteLlm {
            enabled: true,
            named_seed_grants_file: Some(file),
            ..Default::default()
        };
        assert!(LiteLlmGrants::read(&config, &Default::default()).is_err());
        let seeds = [("agent".into(), mcp_identity::secret_hash("rotated"))].into();
        let grants = LiteLlmGrants::read(&config, &seeds).unwrap();
        assert!(grants.for_credential("agent", "id").is_empty());
        assert!(grants.for_credential("previous", "id").is_empty());
        assert_eq!(
            grants.for_credential("rotated", "id"),
            HashSet::from([hash])
        );
    }

    #[test]
    fn two_keys_in_one_workspace_keep_disjoint_virtual_key_allowances() {
        let temp = tempfile::tempdir().unwrap();
        let seed_file = temp.path().join("seeds");
        let credential_file = temp.path().join("credentials");
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let credential = "1".repeat(32);
        let other = "2".repeat(32);
        fs::write(
            &seed_file,
            serde_json::to_vec(&serde_json::json!({"key-a":[a],"key-b":[b]})).unwrap(),
        )
        .unwrap();
        fs::write(
            &credential_file,
            serde_json::to_vec(&serde_json::json!({(credential.clone()):[b]})).unwrap(),
        )
        .unwrap();
        let grants = LiteLlmGrants::read(
            &LiteLlm {
                enabled: true,
                seed_grants_file: Some(seed_file),
                credential_grants_file: Some(credential_file),
                ..Default::default()
            },
            &Default::default(),
        )
        .unwrap();
        assert_eq!(grants.for_credential("key-a", &other), HashSet::from([a]));
        assert_eq!(
            grants.for_credential("key-b", &other),
            HashSet::from([b.clone()])
        );
        assert_eq!(
            grants.for_credential("fresh-token", &credential),
            HashSet::from([b.clone()])
        );
        assert_eq!(
            grants.for_credential("key-a", &credential),
            HashSet::from([b])
        );
        assert!(grants.for_credential("fresh-token", &other).is_empty());
    }
}
