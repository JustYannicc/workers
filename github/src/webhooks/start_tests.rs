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
