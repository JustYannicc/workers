use super::*;

#[test]
fn a_store_that_is_in_use_gets_no_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    let first = Store::open(&path).unwrap();
    std::fs::rename(&path, dir.path().join("moved")).unwrap();
    assert!(matches!(Store::open(&path), Err(Failure::InUse(_))));
    assert!(!path.exists());
    drop(first);
}

#[test]
fn settings_that_cannot_be_used_need_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite3");
    let config = WebhookConfig {
        storage_path: path.display().to_string(),
        queue: String::new(),
        ..Default::default()
    };
    let Err(e) = start::open(&config) else {
        panic!("a queue needs a name")
    };
    let said = e.to_string();
    assert!(said.contains("correct them, then restart it"), "{said}");
    assert!(!said.contains("github::pr::watch"), "{said}");
    assert!(!path.exists());
}
