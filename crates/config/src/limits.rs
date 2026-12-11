use crate::{Backends, ConfigError, error::ensure};

impl Backends {
    pub(crate) fn validate_limits(&self) -> Result<(), ConfigError> {
        let k = &self.k8s;
        if k.enabled {
            ensure(
                k.max_pods < u32::MAX as usize
                    && k.max_events < u32::MAX as usize
                    && i64::try_from(k.max_log_tail_lines).is_ok(),
                "Kubernetes limits exceed the upstream API range",
            )?;
            for n in &k.allowed_namespaces {
                ensure(
                    !n.is_empty()
                        && n.len() <= 63
                        && n.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                        && !n.starts_with('-')
                        && !n.ends_with('-'),
                    "invalid Kubernetes namespace",
                )?;
            }
        }
        let fs = &self.filesystem;
        if fs.enabled {
            ensure(
                i64::try_from(fs.max_workspace_bytes).is_ok(),
                "filesystem quota exceeds supported byte range",
            )?;
            ensure(
                fs.max_workspace_entries > 0,
                "filesystem max_workspace_entries must be positive",
            )?;
        }
        for (enabled, seconds) in [
            (k.enabled, k.timeout_seconds),
            (self.openobserve.enabled, self.openobserve.timeout_seconds),
            (self.prometheus.enabled, self.prometheus.timeout_seconds),
            (self.litellm.enabled, self.litellm.timeout_seconds),
            (self.rustical.enabled, self.rustical.timeout_seconds),
            (self.searxng.enabled, self.searxng.fetch_timeout_seconds),
            (self.searxng.enabled, self.searxng.search_timeout_seconds),
        ] {
            ensure(
                !enabled || (1..=86400).contains(&seconds),
                "backend request deadline must be between one second and one day",
            )?;
        }
        let p = &self.prometheus;
        ensure(
            !p.enabled || (65536..=67108864).contains(&p.max_response_bytes),
            "Prometheus max_response_bytes is out of range",
        )?;
        let r = &self.rustical;
        ensure(
            !r.enabled
                || ((1..=1000).contains(&r.max_results)
                    && (1..=3660).contains(&r.max_range_days)
                    && (65536..=67108864).contains(&r.max_response_bytes)),
            "Rustical limits are out of range",
        )?;
        Ok(())
    }
}
