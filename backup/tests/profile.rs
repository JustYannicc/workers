use backup::{Host, keys::Credentials, restic::Repository};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn restic_can_read_its_s3_profile_twice_without_credentials_in_the_environment() {
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("restic");
    fs::write(
        &stub,
        r#"#!/bin/sh
set -eu
test -z "${AWS_ACCESS_KEY_ID-}${AWS_SECRET_ACCESS_KEY-}${RESTIC_PASSWORD-}"
test -p "$AWS_SHARED_CREDENTIALS_FILE"
read -r password
test "$password" = fixture
for read in first second; do
    test "$(cat "$AWS_SHARED_CREDENTIALS_FILE")" = '[default]
aws_access_key_id = example
aws_secret_access_key = fixture+/='
done
while [ "$1" != --target ]; do shift; done
mkdir -p "$2/project"
echo 'containers: {}' > "$2/project/worker-compose.yaml"
"#,
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
    let host = Host {
        project: dir.path().join("project"),
        home: dir.path().join("backup"),
        restic: stub,
        extra: Default::default(),
        approved: vec![],
        prepare: None,
        omit_buckets: vec![],
    };
    host.initialize().unwrap();
    let mut auth = Credentials {
        password: "fixture".into(),
        aws: Some(("example".into(), "fixture+/=".into())),
    };
    let restore = |auth: &Credentials| {
        Repository {
            host: &host,
            location: "s3:https://example.invalid/bucket".into(),
            auth,
        }
        .rehearse(&"a".repeat(64))
    };
    restore(&auth).unwrap();
    assert!(fs::read_dir(&host.home).unwrap().next().is_none());
    auth.aws = Some(("example".into(), "two\nlines".into()));
    assert!(restore(&auth).is_err());
}
