use anyhow::{Context, ensure};
use rustix::fs::{Mode, OFlags, open};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub(crate) const CASES: [&str; 8] = [
    "filesystem",
    "k8s",
    "litellm",
    "memory",
    "openobserve",
    "prometheus",
    "searxng",
    "time",
];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub schema: u32,
    pub bundle_root: PathBuf,
    pub work_root: PathBuf,
    pub results_path: PathBuf,
    pub inventory: Vec<String>,
}
impl Request {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let file = File::from(
            open(
                path,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .context("cannot open fixture request")?,
        );
        let info = file.metadata().context("cannot inspect fixture request")?;
        ensure!(
            info.is_file() && info.nlink() == 1 && info.len() <= 16384,
            "fixture request must be a bounded regular file"
        );
        let mut bytes = vec![];
        file.take(16385)
            .read_to_end(&mut bytes)
            .context("cannot read fixture request")?;
        ensure!(bytes.len() <= 16384, "fixture request exceeds 16 KiB");
        let request: Self = serde_json::from_slice(&bytes).context("invalid fixture request")?;
        request.ensure_valid()?;
        Ok(request)
    }
    pub fn ensure_valid(&self) -> anyhow::Result<()> {
        ensure!(
            self.schema == 1
                && self.inventory.len() == CASES.len()
                && self
                    .inventory
                    .iter()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>()
                    == CASES.into_iter().collect(),
            "fixture requires every backend exactly once"
        );
        for path in [&self.bundle_root, &self.work_root, &self.results_path] {
            ensure!(
                path.is_absolute()
                    && path.as_os_str().len() <= 4096
                    && path
                        .components()
                        .all(|part| matches!(part, Component::RootDir | Component::Normal(_))),
                "fixture paths must be normalized and absolute"
            );
        }
        ensure!(
            !self.bundle_root.starts_with(&self.work_root)
                && !self.work_root.starts_with(&self.bundle_root),
            "fixture source and work roots must be disjoint"
        );
        ensure!(
            self.results_path.parent() == Some(self.work_root.as_path()),
            "fixture report must stay in its owned work root"
        );
        let info = std::fs::symlink_metadata(&self.work_root)
            .context("cannot inspect fixture work root")?;
        ensure!(
            info.is_dir()
                && info.uid() == rustix::process::geteuid().as_raw()
                && info.mode() & 0o077 == 0,
            "fixture work root must be owned and private"
        );
        Ok(())
    }
    pub fn bins(&self) -> PathBuf {
        self.bundle_root.join("bin")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn request_requires_all_cases_and_separate_private_work_and_report_roots() {
        let root = tempfile::tempdir().unwrap();
        let work = root.path().join("work");
        fs::create_dir(&work).unwrap();
        fs::set_permissions(&work, fs::Permissions::from_mode(0o700)).unwrap();
        let value = serde_json::json!({"schema":1,"bundle_root":root.path().join("bundle"),"work_root":work,"results_path":work.join("results.json"),"inventory":CASES});
        let request: Request = serde_json::from_value(value.clone()).unwrap();
        request.ensure_valid().unwrap();
        let mut unknown = value.clone();
        unknown["unknown"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Request>(unknown).is_err());
        for field in ["inventory", "work_root", "results_path", "schema"] {
            let mut wrong = value.clone();
            match field {
                "inventory" => wrong[field] = serde_json::json!(vec!["time"; 8]),
                "work_root" => wrong[field] = wrong["bundle_root"].clone(),
                "results_path" => {
                    wrong[field] = serde_json::json!(root.path().join("outside.json"))
                }
                _ => wrong[field] = serde_json::json!(2),
            }
            assert!(
                serde_json::from_value::<Request>(wrong)
                    .unwrap()
                    .ensure_valid()
                    .is_err(),
                "{field}"
            );
        }
        fs::set_permissions(work, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(request.ensure_valid().is_err());
    }
    #[test]
    fn request_reader_refuses_links_nonregular_files_oversize_and_duplicate_known_fields() {
        let root = tempfile::tempdir().unwrap();
        assert!(Request::read(root.path()).is_err());
        let path = root.path().join("request.json");
        fs::write(&path, vec![b' '; 16385]).unwrap();
        assert!(Request::read(&path).is_err());
        let link = root.path().join("linked");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(Request::read(&link).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"schema":1,"schema":2}"#).is_err());
    }
}
