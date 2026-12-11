use serde_json::Value;

pub fn credentials(value: &mut Value) {
    match value {
        Value::Object(object) => {
            let named_credential = ["key", "setting_key", "name"]
                .iter()
                .filter_map(|key| object.get(*key).and_then(Value::as_str))
                .any(is_credential_field);
            if named_credential {
                for key in ["value", "setting_value", "default_value", "effective_value"] {
                    if let Some(value) = object.get_mut(key) {
                        *value = Value::String("[redacted]".into());
                    }
                }
            }
            for (key, value) in object {
                let key = key.to_ascii_lowercase().replace('-', "_");
                if is_credential_field(&key) {
                    *value = Value::String("[redacted]".into());
                } else {
                    credentials(value);
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                credentials(value);
            }
        }
        Value::String(text) => {
            if let Ok(mut url) = url::Url::parse(text)
                && url.has_host()
            {
                let _ = url.set_username("");
                let _ = url.set_password(None);
                let pairs = url
                    .query_pairs()
                    .map(|(key, value)| {
                        let value = if is_credential_field(&key)
                            || matches!(
                                key.to_ascii_lowercase().as_str(),
                                "key" | "auth" | "sig" | "signature" | "code"
                            ) {
                            "[redacted]".into()
                        } else {
                            value.into_owned()
                        };
                        (key.into_owned(), value)
                    })
                    .collect::<Vec<_>>();
                if !pairs.is_empty() {
                    url.query_pairs_mut().clear().extend_pairs(pairs);
                }
                *text = url.into();
            }
        }
        _ => {}
    }
}

fn is_credential_field(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase().replace(['-', '.'], "_");
    let key = normalized.as_str();
    matches!(
        key,
        "password"
            | "secret"
            | "token"
            | "api_key"
            | "apikey"
            | "authorization"
            | "proxy_authorization"
            | "cookie"
            | "set_cookie"
            | "credential"
            | "credentials"
            | "headers"
            | "passcode"
            | "auth_ext"
            | "password_ext"
            | "salt"
            | "private_key"
            | "access_key"
            | "access_key_id"
            | "secret_access_key"
            | "signing_key"
    ) || ["_password", "_secret", "_token", "_api_key", "_private_key"]
        .iter()
        .any(|suffix| key.ends_with(suffix))
}

pub fn upstream_secrets(value: &mut Value, secrets: &[String]) {
    match value {
        Value::String(text) => {
            for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
                *text = text.replace(secret, "[redacted upstream credential]");
            }
        }
        Value::Array(values) => {
            for value in values {
                upstream_secrets(value, secrets);
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                upstream_secrets(value, secrets);
            }
        }
        _ => {}
    }
}
