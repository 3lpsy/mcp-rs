use super::directory::{CreateDirArgs, create_directory};
use super::read::{ReadFileArgs, ReadMultipleArgs, read_file, read_multiple_files};
use super::sessions::{DescribeSessionArgs, describe_session};
use super::write::{WriteFileArgs, write_file};
use crate::sandbox::{load_sessions, session_root_path};
use crate::server::Config;
use mcp_backend_shared::TenantCtx;
use std::sync::Arc;

fn cfg_with(tmp: &std::path::Path) -> Arc<Config> {
    Arc::new(Config {
        data_root: tmp.to_path_buf(),
        max_file_bytes: 10 * 1024 * 1024,
        max_read_batch: 32,
        max_edits: 64,
        max_edit_bytes: 256 * 1024,
        max_description: 1024,
        max_tenant_bytes: 16 * 1024 * 1024,
        max_tenant_entries: 64,
        max_sessions: 16,
        max_dir_entries: 2000,
        max_tree_depth: 32,
        max_tree_nodes: 5000,
        max_search_hits: 2000,
        max_session_id_chars: 128,
        locks: dashmap::DashMap::new(),
        index_locks: dashmap::DashMap::new(),
    })
}

fn tenant(s: &str) -> TenantCtx {
    TenantCtx::new(
        &mcp_backend_shared::sha256_hex(s)[..32],
        &"0".repeat(32),
        Default::default(),
        Default::default(),
    )
    .unwrap()
}

#[tokio::test]
async fn write_then_read() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    write_file(
        &cfg,
        &t,
        WriteFileArgs {
            session_id: "s1".into(),
            path: "hello.txt".into(),
            content: "hi there".into(),
        },
    )
    .await
    .unwrap();
    let r = read_file(
        &cfg,
        &t,
        ReadFileArgs {
            session_id: "s1".into(),
            path: "hello.txt".into(),
        },
    )
    .await
    .unwrap();
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("hi there"));
}

#[tokio::test]
async fn rejects_escape() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    let r = read_file(
        &cfg,
        &t,
        ReadFileArgs {
            session_id: "s1".into(),
            path: "../../etc/passwd".into(),
        },
    )
    .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn write_to_a_directory_is_refused_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    for path in ["/", "."] {
        let args = WriteFileArgs {
            session_id: "s1".into(),
            path: path.into(),
            content: "x".repeat(1024),
        };
        assert!(write_file(&cfg, &t, args).await.is_err());
    }
    let workspace = t.directory(dir.path(), "filesystem");
    let names: Vec<_> = std::fs::read_dir(&workspace)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 2, "only the session and its index: {names:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_new_sessions_all_reach_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    let mut calls = tokio::task::JoinSet::new();
    for i in 0..16 {
        let (cfg, t) = (cfg.clone(), t.clone());
        calls.spawn(async move {
            let args = DescribeSessionArgs {
                session_id: format!("s{i}"),
                description: format!("task {i}"),
            };
            describe_session(&cfg, &t, args).await.map(drop)
        });
    }
    while let Some(call) = calls.join_next().await {
        call.unwrap().unwrap();
    }
    assert_eq!(load_sessions(&cfg, &t).unwrap().len(), 16);
}

#[tokio::test]
async fn directories_and_empty_files_count_against_the_entry_quota() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    let deep = CreateDirArgs {
        session_id: "s1".into(),
        path: vec!["a"; 65].join("/"),
    };
    assert!(create_directory(&cfg, &t, deep).await.is_err());
    let root = session_root_path(&cfg, &t, "s1").unwrap();
    assert!(!root.join("a").exists(), "a refused call creates nothing");
    let empty = |i: usize| WriteFileArgs {
        session_id: "s1".into(),
        path: format!("f{i}"),
        content: String::new(),
    };
    for i in 0..64 {
        write_file(&cfg, &t, empty(i)).await.unwrap();
    }
    assert!(write_file(&cfg, &t, empty(64)).await.is_err());
    write_file(&cfg, &t, empty(0)).await.unwrap();
}

#[tokio::test]
async fn batch_reads_share_one_byte_budget() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    let big = WriteFileArgs {
        session_id: "s1".into(),
        path: "a".into(),
        content: "x".repeat(4 << 20),
    };
    write_file(&cfg, &t, big).await.unwrap();
    let args = ReadMultipleArgs {
        session_id: "s1".into(),
        paths: vec!["a".into(), "/a".into(), "./a".into()],
    };
    let r = read_multiple_files(&cfg, &t, args).await.unwrap();
    let body: serde_json::Value =
        serde_json::from_str(&r.content[0].as_text().unwrap().text).unwrap();
    assert_eq!(body["a"]["ok"], true);
    assert_eq!(body["/a"]["ok"], true);
    assert_eq!(
        body["./a"]["ok"], false,
        "aliases cannot exceed max_file_bytes in total"
    );
}
