use super::*;
use std::os::unix::fs::symlink;

fn command(args: &[&str]) -> Request {
    let command = Cli::try_parse_from(std::iter::once("rustshare").chain(args.iter().copied()))
        .unwrap()
        .command;
    Request {
        command,
        guest: String::new(),
        account: String::new(),
    }
}

#[test]
fn admin_changes_are_live_and_persistent() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let folder = data.join("课程 资料");
    fs::create_dir_all(&folder).unwrap();
    let db = Store::load(tmp.path().join("config")).unwrap();
    let runtime = Runtime::new().unwrap();
    let mut d = Daemon {
        runtime: &runtime,
        db,
        data: data.clone(),
        public: ([192, 168, 0, 3], 8080).into(),
        bind: ([127, 0, 0, 1], 0).into(),
        server: None,
    };
    let folder_arg = folder.to_str().unwrap();
    let mut add = command(&[
        "share", "add", folder_arg, "--mode", "private", "--user", "alice",
    ]);
    add.account = "private-password".into();
    let result = d.handle(add).unwrap();
    let id = result.split_whitespace().next().unwrap();
    assert!(result.contains("http://192.168.0.3:8080/课程%20资料"));
    assert!(d.server.as_ref().unwrap().alive());
    assert!(d.handle(command(&["user", "remove", id, "alice"])).is_err());
    d.handle(command(&["share", "pause", id])).unwrap();
    assert!(d.server.is_none());
    let mut cmd = command(&["user", "set", id, "bob", "--writable"]);
    cmd.account = "blocked-secret".into();
    d.handle(cmd).unwrap();
    assert!(d.server.is_none());
    d.handle(command(&[
        "share",
        "edit",
        id,
        "--max-mb",
        "10",
        "--expires",
        "0",
    ]))
    .unwrap();
    d.handle(command(&["share", "resume", id])).unwrap();
    assert!(d.server.is_some());
    d.handle(command(&["stop"])).unwrap();
    assert!(d.server.is_none());
    d.handle(command(&["start"])).unwrap();
    assert!(d.server.is_some());
    d.handle(command(&["user", "remove", id, "alice"])).unwrap();
    let stored = fs::read_to_string(d.db.dir.join("shares.json")).unwrap();
    assert!(!stored.contains("blocked-secret"));
    let saved: Config = serde_json::from_str(&stored).unwrap();
    assert!(saved.running && saved.shares[0].account("bob").unwrap().writable);
    assert_eq!(saved.shares[0].max_mb, 10);
    assert!(
        d.handle(command(&["share", "add", folder_arg, "--mode", "inbox"]))
            .is_err()
    );
    d.handle(command(&["share", "remove", id])).unwrap();
    assert!(folder.is_dir() && d.server.is_none());
}

#[test]
fn data_mount_is_the_only_share_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let private = tmp.path().join("config");
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(private.join("folder")).unwrap();
    symlink(&private, root.join("link")).unwrap();
    fs::create_dir(root.join(".hidden")).unwrap();
    for p in [
        private,
        root.join("../config"),
        root.join("link/folder"),
        root.join(".hidden"),
    ] {
        assert!(check_paths(&[p], &root).is_err());
    }
    assert!(check_paths(std::slice::from_ref(&root), &root).is_ok());
}
