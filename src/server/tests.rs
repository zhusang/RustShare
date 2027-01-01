// Loopback integration tests.

use super::*;
use crate::state::{Config, Password, Store};
use std::{fs, net::Ipv4Addr};

#[test]
fn container_hosts_must_be_private_even_on_a_wildcard_listener() {
    let bind = ([0, 0, 0, 0], 8787).into();
    for host in ["127.0.0.1:8080", "192.168.0.2", "10.0.0.4:8787"] {
        assert!(allowed_host(host, bind));
    }
    for host in ["0.0.0.0:8787", "example.org", "203.0.113.1:8787"] {
        assert!(!allowed_host(host, bind));
    }
}

#[cfg(unix)]
#[test]
fn symlinks_and_hidden_files_are_never_served() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("public");
    let other = temp.path().join("private");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(other.join("file"), b"secret").unwrap();
    fs::write(root.join(".hidden"), b"secret").unwrap();
    symlink(&other, root.join("outside")).unwrap();
    symlink(other.join("file"), root.join("link")).unwrap();
    let s = share(&root, Mode::Exchange);
    assert!(files::list(&s, "").unwrap().is_empty());
    for path in [".hidden", "outside/file", "link"] {
        assert!(files::resolve(&s, path).is_none());
    }
    assert!(files::upload_dir(&s, "", "outside/subfolder").is_none());
    assert!(!other.join("subfolder").exists());
}

fn share(dir: &std::path::Path, mode: Mode) -> Share {
    Share {
        id: state::token(),
        name: "课程资料".into(),
        alias: None,
        listed: false,
        paths: vec![dunce::canonicalize(dir).unwrap()],
        folder: dir.is_dir(),
        mode,
        password: None,
        accounts: vec![],
        expires: 0,
        max_mb: 1,
        enabled: true,
    }
}

#[test]
fn valid_ranges_and_windows_names() {
    for name in [
        "",
        ".",
        "..",
        "C:folder",
        "a/b",
        "..\\secret",
        "nul.txt",
        "Lpt9",
        "x:stream",
        "foo. ",
        "a.url",
        "test.lnk",
        "desktop.ini",
        "foo.",
        "bad\nname",
    ] {
        assert!(!files::upload_name(name), "{name}");
    }
    assert!(files::upload_name("12 月报表 (1).xlsx"));
    assert_eq!(byte_range("bytes=-2", 12), Some((10, 11)));
    assert_eq!(byte_range("bytes=0-100", 12), Some((0, 11)));
    for r in [
        "bytes=3-2",
        "bytes=-0",
        "bytes=0-3,4-9",
        "bytes=20-",
        "garbage",
    ] {
        assert_eq!(byte_range(r, 12), None);
    }
    assert_eq!(byte_range("bytes=0-", 0), None);
}

#[test]
fn local_server_flow() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("public");
    fs::create_dir_all(data.join("目录")).unwrap();
    let file = data.join("目录/你好 a.mp4");
    fs::write(&file, b"1234567890").unwrap();
    let inbox = tmp.path().join("交作业");
    fs::create_dir(&inbox).unwrap();
    let app = tmp.path().join("app");
    let db = Store::load(app.clone()).unwrap();
    let read = share(&data, Mode::Read);
    let dropbox = share(&inbox, Mode::Inbox);
    let exchange = share(&data, Mode::Exchange);
    let mut locked = share(&file, Mode::Read);
    locked.password = Some(Password::new("安全测试123"));
    locked.alias = Some("video".into());
    let mut gone = read.clone();
    gone.id = state::token();
    gone.expires = now() - 1;
    assert!(dropbox.overlaps(&share(&inbox, Mode::Read)));
    assert!(!read.overlaps(&dropbox));
    assert!(files::prepare(&[tmp.path().into()], &app, Default::default()).is_err());
    let mut cfg = Config {
        shares: vec![
            read.clone(),
            exchange.clone(),
            dropbox.clone(),
            locked.clone(),
            gone.clone(),
        ],
        running: true,
        ..Default::default()
    };
    db.save(cfg.clone()).unwrap();
    assert!(
        !fs::read_to_string(app.join("shares.json"))
            .unwrap()
            .contains("安全测试123")
    );
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = Server::start(&rt, db.clone(), (Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let url = |x: &Share| format!("http://{}/s/{}", server.addr, x.id);
    rt.block_on(async {
        let client=reqwest::Client::builder().no_proxy().build().unwrap();
        let get=|s:&Share,suffix:&str|client.get(format!("{}{suffix}",url(s)));
        let put=|s:&Share,path:&str|client.put(format!("{}/upload?{path}",url(s))).header("X-RustShare","1");
        assert_eq!(get(&read,"/list").header("host","not-the-listener.invalid").send().await.unwrap().status(),403);
        assert_eq!(get(&read,"/list").header("host","8.8.8.8:8787").send().await.unwrap().status(),403);
        assert_eq!(get(&read,"/list").header("host","192.168.1.20:8787").send().await.unwrap().status(),200);
        assert_eq!(get(&read,"/list").header("host","10.0.0.5:8080").send().await.unwrap().status(),200);
        assert_eq!(get(&gone,"/list").send().await.unwrap().status(),410);
        let items=get(&read,"/list").send().await.unwrap().json::<Value>().await.unwrap();
        assert_eq!(items["entries"][0]["name"],"目录");
        let f=||get(&read,"/file").query(&[("path","目录/你好 a.mp4"),("view","true")]);
        let part=f().header(h::RANGE,"bytes=2-5").send().await.unwrap();
        assert_eq!(part.status(),206);
        assert_eq!(part.headers()[h::CONTENT_TYPE],"video/mp4");
        assert_eq!(part.text().await.unwrap(),"3456");
        assert_eq!(f().header(h::RANGE,"bytes=400-").send().await.unwrap().status(),416);
        assert_eq!(f().send().await.unwrap().text().await.unwrap(),"1234567890");
        for rel in ["../app/shares.json","..\\app\\shares.json","/app/shares.json","目录/../file","C:evil","目录/你好 a.mp4:hidden"] {
            assert_eq!(get(&read,"/file").query(&[("path",rel)]).send().await.unwrap().status(),404);
        }
        assert_eq!(put(&read,"name=n").send().await.unwrap().status(),403);
        assert_eq!(put(&exchange,"name=n").header("origin","https://other.invalid").send().await.unwrap().status(),403);
        assert_eq!(put(&exchange,"name=..%5cnew.txt").send().await.unwrap().status(),400);
        // Check the advertised size before sending a body. A real sender may see a TCP
        // reset on Windows if it keeps sending bytes after the server rejects them.
        let mut socket=tokio::net::TcpStream::connect(server.addr).await.unwrap();
        let wire=format!("PUT /s/{}/upload?name=n HTTP/1.1\r\nHost: {}\r\nX-RustShare: 1\r\nContent-Length: 1048577\r\nExpect: 100-continue\r\n\r\n",exchange.id,server.addr);
        socket.write_all(wire.as_bytes()).await.unwrap();
        let mut response=[0;32];
        socket.read_exact(&mut response).await.unwrap();
        assert!(response.starts_with(b"HTTP/1.1 413"));
        assert!(!data.join("n").exists());
        let pair=||put(&exchange,"name=file.txt").body("contents").send();
        let (a,b)=tokio::join!(pair(),pair());
        assert_eq!(a.unwrap().status(),200);
        assert_eq!(b.unwrap().status(),200);
        assert_eq!(fs::read_to_string(data.join("file (1).txt")).unwrap(),"contents");
        assert_eq!(put(&dropbox,"name=file.txt").send().await.unwrap().status(),400);
        assert_eq!(put(&dropbox,"name=file.txt&owner=Lin").body("private").send().await.unwrap().status(),200);
        assert_eq!(fs::read_to_string(inbox.join("Lin/file.txt")).unwrap(),"private");
        assert_eq!(get(&dropbox,"/list").send().await.unwrap().json::<Value>().await.unwrap()["entries"],json!([]));
        assert_eq!(get(&dropbox,"/file?path=Lin/file.txt").send().await.unwrap().status(),403);
        assert_eq!(get(&dropbox,"/archive").send().await.unwrap().status(),403);
        assert_eq!(get(&dropbox,"/archive?path=Lin").send().await.unwrap().status(),403);
        assert_eq!(get(&gone,"/archive").send().await.unwrap().status(),410);
        assert_eq!(get(&dropbox,"/list?path=Lin").send().await.unwrap().status(),403);
        assert_eq!(get(&locked,"/list").send().await.unwrap().status(),401);
        assert_eq!(get(&locked,"/archive").send().await.unwrap().status(),401);
        let video = format!("http://{}/video", server.addr);
        let download = || client.get(format!("{video}/file")).query(&[("path","你好 a.mp4")]);
        assert_eq!(download().send().await.unwrap().status(), 401);
        let login = client.post(format!("{video}/access")).header("x-rustshare","1")
            .json(&json!({"password":"安全测试123"})).send().await.unwrap();
        let session = login.headers()[h::SET_COOKIE].to_str().unwrap();
        assert!(session.contains("Path=/video/;"));
        let video_cookie = session.split(';').next().unwrap();
        let content = download().header(h::COOKIE,video_cookie).send().await.unwrap();
        assert_eq!(content.text().await.unwrap(),"1234567890");
        let auth=|pw:&str|client.post(format!("{}/access",url(&locked))).header("x-rustshare","1").json(&json!({"password":pw})).send();
        assert_eq!(auth("bad").await.unwrap().status(),401);
        let res=auth("安全测试123").await.unwrap();
        assert_eq!(res.status(),204);
        let cookie=res.headers()[h::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
        let verified=||get(&locked,"/list").header(h::COOKIE,cookie).send();
        assert_eq!(verified().await.unwrap().status(),200);
        cfg.shares[3].enabled=false;
        db.save(cfg.clone()).unwrap();
        assert_eq!(verified().await.unwrap().status(),410);
        assert_eq!(download().header(h::COOKIE,video_cookie).send().await.unwrap().status(),410);
        cfg.shares[3].enabled=true;
        db.save(cfg.clone()).unwrap();
        assert_eq!(verified().await.unwrap().status(),401);
    });
    drop(server);
    drop(rt);
    drop(db);
    assert_eq!(
        Store::load(app)
            .unwrap()
            .config
            .read()
            .unwrap()
            .shares
            .len(),
        5
    );
}

#[test]
fn folder_archives_preserve_only_visible_entries() {
    use std::io::{Cursor, Read};
    use zip::ZipArchive;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("host-only");
    let dir = root.join("课件 #1+%");
    fs::create_dir_all(dir.join("空目录")).unwrap();
    fs::create_dir_all(dir.join(".hidden")).unwrap();
    fs::write(dir.join(".hidden/secret.txt"), "private").unwrap();
    fs::write(dir.join(".tmp"), "unfinished").unwrap();
    fs::write(dir.join("空.txt"), []).unwrap();
    let mut content = vec![0; 512 * 1024];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut content);
    fs::write(dir.join("笔记.bin"), &content).unwrap();
    let single = root.join("outside.txt");
    fs::write(&single, "root").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&single, dir.join("link")).unwrap();

    let mut share_dir = share(&root, Mode::Read);
    share_dir.alias = Some("公共资料".into());
    let one = share(&single, Mode::Read);
    let db = Store::load(tmp.path().join("config")).unwrap();
    db.save(Config {
        shares: vec![share_dir.clone(), one.clone()],
        running: true,
        ..Default::default()
    })
    .unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = Server::start(&rt, db.clone(), (Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let origin = format!("http://{}", server.addr);
    rt.block_on(async {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("{origin}/公共资料/archive");
        let archive = |path: &str| client.get(&url).query(&[("path", path)]).send();
        for path in [
            "../config",
            "/课件",
            "课件 #1+%/.hidden",
            "outside.txt",
            "missing",
        ] {
            assert_eq!(archive(path).await.unwrap().status(), 404, "{path}");
        }
        let single_url = format!("{origin}/s/{}", one.id);
        let list = client
            .get(format!("{single_url}/list"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(list["canArchive"], false);
        assert_eq!(
            client
                .get(format!("{single_url}/archive"))
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
        let head = client.head(&url).send().await.unwrap();
        assert_eq!(head.status(), 200);
        assert_eq!(head.headers()[h::CONTENT_TYPE], "application/zip");
        assert!(head.bytes().await.unwrap().is_empty());
        let root = archive("").await.unwrap();
        assert_eq!(root.status(), 200);
        assert_eq!(root.headers()[h::CACHE_CONTROL], "private, no-store");
        let disposition = root.headers()[h::CONTENT_DISPOSITION].to_str().unwrap();
        assert_eq!(
            percent_encoding::percent_decode_str(disposition)
                .decode_utf8()
                .unwrap(),
            "attachment; filename*=UTF-8''公共资料.zip"
        );
        let zip = ZipArchive::new(Cursor::new(root.bytes().await.unwrap())).unwrap();
        assert_eq!(zip.len(), 6);
        assert!(
            zip.file_names()
                .all(|name| name.unwrap().starts_with("公共资料/"))
        );
        assert!(
            zip.file_names()
                .any(|name| name.unwrap() == "公共资料/课件 #1+%/空目录/")
        );

        let sub = archive("课件 #1+%").await.unwrap();
        let mut zip = ZipArchive::new(Cursor::new(sub.bytes().await.unwrap())).unwrap();
        assert_eq!(zip.len(), 4);
        assert!(zip.by_name("课件 #1+%/").unwrap().is_dir());
        assert!(zip.by_name("课件 #1+%/空目录/").unwrap().is_dir());
        assert_eq!(zip.by_name("课件 #1+%/空.txt").unwrap().size(), 0);
        let mut data = Vec::new();
        zip.by_name("课件 #1+%/笔记.bin")
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        assert_eq!(data, content);
        let log = db.log.lock().unwrap();
        assert_eq!(log.counts[&share_dir.id][0], 2);
        assert_eq!(log.events[0].file, "课件 #1+%.zip");
    });
}

#[tokio::test]
async fn archive_respects_revocation_and_releases_slots_on_disconnect() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("public");
    fs::create_dir(&root).unwrap();
    // Keep both producers busy until their bounded output queues are consumed.
    let mut bytes = vec![0; 1024 * 1024];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    fs::write(root.join("large.bin"), bytes).unwrap();
    let share = share(&root, Mode::Read);
    let site = Site {
        store: Store::load(tmp.path().join("config")).unwrap(),
        online: Arc::new(AtomicBool::new(true)),
    };
    Arc::make_mut(&mut site.store.config.write().unwrap())
        .shares
        .push(share.clone());
    let request = || {
        archive::download(
            State(site.clone()),
            Path(ShareRoute {
                id: share.id.clone(),
                alias: String::new(),
            }),
            ConnectInfo((Ipv4Addr::LOCALHOST, 0).into()),
            HeaderMap::new(),
            Query(Params::default()),
            axum::http::Method::GET,
        )
    };
    let mut first = request().await.unwrap().into_body().into_data_stream();
    let second = request().await.unwrap();
    assert_eq!(request().await.unwrap_err(), BUSY);
    assert!(first.next().await.unwrap().unwrap().starts_with(b"PK"));
    Arc::make_mut(&mut site.store.config.write().unwrap()).shares[0].enabled = false;
    assert!(first.next().await.unwrap().is_err());
    drop(first);
    drop(second);
    let _released =
        tokio::time::timeout(Duration::from_secs(5), site.store.archives.acquire_many(2))
            .await
            .unwrap()
            .unwrap();
}

#[test]
fn named_links_and_legacy_config() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("项目 #1");
    fs::create_dir(&root).unwrap();
    let mut s = share(&root, Mode::Read);
    s.name = "项目 #1".into();
    let mut old = serde_json::to_value(&s).unwrap();
    old.as_object_mut().unwrap().remove("listed");
    assert!(old.get("alias").is_none());
    let old: Share = serde_json::from_value(old).unwrap();
    assert!(!old.on_home());
    assert_eq!(old.link_path(), format!("/s/{}", s.id));

    let mut cfg = Config::default();
    for reserved in ["s", "Reader", "CATALOG.JSON", "favicon.ico"] {
        assert_eq!(cfg.alias_for("", reserved), format!("{reserved}-2"));
    }
    assert_eq!(cfg.alias_for("", ".."), "共享目录");
    assert_eq!(cfg.alias_for("", "A/B\\C"), "A-B-C");
    s.alias = Some(cfg.alias_for(&s.id, "项目 #1?% +;"));
    assert_eq!(s.link_path(), "/项目%20%231%3F%25%20%2B%3B");
    s.alias = Some(cfg.alias_for(&s.id, &s.name));
    s.enabled = false;
    cfg.shares.push(s.clone());
    let mut second = share(&root, Mode::Read);
    second.name = s.name.clone();
    second.alias = Some(cfg.alias_for(&second.id, &second.name));
    assert_eq!(second.link_path(), "/项目%20%231-2");
    cfg.shares.push(second.clone());
    assert_eq!(cfg.alias_for("", &s.name), "项目 #1-3");
    cfg.shares.remove(0);
    assert_eq!(cfg.alias_for(&second.id, &second.name), "项目 #1-2");
    cfg.shares[0].alias = Some("ReadMe".into());
    assert_eq!(cfg.alias_for("", "readme"), "readme-2");
}

#[test]
fn file_aliases_share_the_directory_namespace() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("报表.txt");
    fs::write(&path, "sample").unwrap();
    let mut cfg = Config::default();
    assert_eq!(cfg.file_alias("", "  "), Ok(None));
    for invalid in [
        "/",
        ".",
        "..",
        "a/b",
        "a\\b",
        "a\nb",
        "http://host/x",
        "s",
        "Reader",
        "CATALOG.JSON",
        "favicon.ico",
    ] {
        assert!(cfg.file_alias("", invalid).is_err(), "{invalid}");
    }
    assert!(cfg.file_alias("", &"长".repeat(129)).is_err());

    let mut file = share(&path, Mode::Read);
    file.alias = cfg.file_alias(&file.id, " /Report #1 ").unwrap();
    file.listed = true;
    assert_eq!(file.link_path(), "/Report%20%231");
    assert_eq!(file.display_name(), file.name);
    assert!(!file.on_home());
    file.enabled = false;
    cfg.shares.push(file.clone());
    assert_eq!(cfg.file_alias(&file.id, "Report #1").unwrap(), file.alias);
    assert!(cfg.file_alias("", "report #1").is_err());
    assert_eq!(cfg.alias_for("", "report #1"), "report #1-2");

    let mut directory = share(tmp.path(), Mode::Read);
    directory.alias = Some("资料".into());
    directory.expires = now() - 1;
    cfg.shares.push(directory);
    assert!(cfg.file_alias(&file.id, "资料").is_err());
}

#[test]
fn homepage_visibility_and_authorization() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("host-path-not-public");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("inside.txt"), "only after login").unwrap();
    let dir = tmp.path().join("preferences");
    let db = Store::load(dir.clone()).unwrap();
    let mut visible = share(&root, Mode::Read);
    visible.alias = Some("课程资料".into());
    visible.listed = true;
    let mut locked = share(&root, Mode::Private);
    locked.alias = Some("内部 #1".into());
    locked.listed = true;
    locked.accounts.push(state::Account {
        name: "user-not-public".into(),
        password: Password::new("test-password"),
        writable: true,
    });
    let mut hidden = share(&root, Mode::Read);
    hidden.alias = Some("隐藏目录".into());
    let mut paused = share(&root, Mode::Read);
    paused.alias = Some("暂停目录".into());
    paused.listed = true;
    paused.enabled = false;
    let mut expired = share(&root, Mode::Read);
    expired.alias = Some("到期目录".into());
    expired.listed = true;
    expired.expires = now() - 1;
    let mut cfg = Config {
        running: true,
        shares: vec![
            visible.clone(),
            locked.clone(),
            hidden,
            paused,
            expired,
            share(&root, Mode::Inbox),
        ],
        ..Default::default()
    };
    db.save(cfg.clone()).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = Server::start(&rt, db.clone(), (Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let origin = format!("http://{}", server.addr);
    rt.block_on(async {
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let get = |path: &str| http.get(format!("{origin}{path}")).send();
        assert_eq!(get("/").await.unwrap().status(), 200);
        let res = get("/catalog.json").await.unwrap();
        assert_eq!(res.headers()[h::CACHE_CONTROL], "private, no-store");
        let data = res.json::<Value>().await.unwrap();
        assert_eq!(
            data,
            json!([
                {"name":"课程资料","path":"/课程资料","mode":"read","locked":false,"expires":0},
                {"name":"内部 #1","path":"/内部%20%231","mode":"private","locked":false,"expires":0}
            ])
        );
        for path in [
            "/课程资料",
            "/课程资料/",
            "/课程资料/list",
            "/隐藏目录/list",
        ] {
            assert_eq!(get(path).await.unwrap().status(), 200, "{path}");
        }
        for path in [
            "/暂停目录",
            "/到期目录/list",
            "/host-path-not-public/list",
            "/伪造/list",
        ] {
            assert_eq!(get(path).await.unwrap().status(), 410, "{path}");
        }
        let original = format!("/s/{}/list", visible.id);
        assert_eq!(get(&original).await.unwrap().status(), 200);
        for base in [locked.link_path(), format!("/s/{}", locked.id)] {
            for op in ["list", "file?path=inside.txt", "archive"] {
                assert_eq!(get(&format!("{base}/{op}")).await.unwrap().status(), 401);
            }
        }
        let upload = http
            .put(format!("{origin}/课程资料/upload?name=test.txt"))
            .header("X-RustShare", "1")
            .body("no")
            .send()
            .await
            .unwrap();
        assert_eq!(upload.status(), 403);
        assert!(!root.join("test.txt").exists());
        cfg.shares[0].alias = None;
        cfg.shares[0].listed = false;
        cfg.shares[1].listed = false;
        db.save(cfg.clone()).unwrap();
        assert_eq!(get("/课程资料/list").await.unwrap().status(), 410);
        assert_eq!(get(&original).await.unwrap().status(), 200);
        assert_eq!(get("/内部%20%231/list").await.unwrap().status(), 401);
        assert_eq!(
            get("/catalog.json")
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap(),
            json!([])
        );
    });
    drop(server);
    drop(rt);
    drop(db);
    let loaded = Store::load(dir).unwrap();
    let cfg = loaded.config.read().unwrap();
    assert_eq!(cfg.shares[1].link_path(), "/内部%20%231");
    assert!(!cfg.shares[1].on_home());
}

#[test]
#[ignore = "Starts an isolated loopback fixture for browser checks"]
fn browser_fixture() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("测试资料");
    let inbox = tmp.path().join("周报收集");
    fs::create_dir_all(root.join("活动照片")).unwrap();
    fs::create_dir_all(&inbox).unwrap();
    fs::write(root.join("课程说明.txt"), "Study").unwrap();
    for obj in [
        "培训手册.pdf",
        "风景.png",
        "分享会.mp4",
        "日程表.xlsx",
        "语音.mp3",
    ] {
        fs::copy(std::path::Path::new(".work").join(obj), root.join(obj)).unwrap();
    }
    let db = Store::load(tmp.path().join("private")).unwrap();
    let mut drops = share(&inbox, Mode::Inbox);
    drops.name = "周报收集".into();
    let mut exchange = share(&root, Mode::Exchange);
    exchange.name = "设计素材 #1".into();
    exchange.password = Some(Password::new("123456"));
    let mut team = share(&root, Mode::Read);
    team.accounts = vec![
        state::Account {
            name: "小林".into(),
            password: Password::new("writer-test"),
            writable: true,
        },
        state::Account {
            name: "只读成员".into(),
            password: Password::new("read-test"),
            writable: false,
        },
    ];
    let mut private = team.clone();
    private.id = state::token();
    private.name = "项目文档".into();
    private.mode = Mode::Private;
    let single = share(&root.join("课程说明.txt"), Mode::Read);
    let mut cfg = Config {
        ip: Ipv4Addr::LOCALHOST,
        running: true,
        shares: vec![team, drops, exchange, private, single],
        ..Default::default()
    };
    for (name, mode) in [("直播间工具", Mode::Read), ("照片交换", Mode::Exchange)] {
        let dir = tmp.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        let mut s = share(&dir, mode);
        s.name = name.into();
        cfg.shares.push(s);
    }
    for i in 0..cfg.shares.len() {
        let s = &cfg.shares[i];
        if !s.folder || s.mode == Mode::Inbox {
            continue;
        }
        cfg.shares[i].alias = Some(cfg.alias_for(&s.id, &s.name));
        cfg.shares[i].listed = true;
    }
    db.save(cfg.clone()).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = Server::start(&rt, db, (Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let urls: Vec<_> = cfg
        .shares
        .iter()
        .take(5)
        .map(|s| format!("http://{}{}", server.addr, s.link_path()))
        .collect();
    let manifest = std::path::Path::new(".work/fixture.json");
    fs::write(manifest, serde_json::to_vec(&urls).unwrap()).unwrap();
    for _ in 0..900 {
        if !manifest.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn per_directory_roles_and_revocation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("team");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a.txt"), "private document").unwrap();
    let dir = tmp.path().join("settings");
    let db = Store::load(dir.clone()).unwrap();
    let mut team = share(&root, Mode::Read);
    let legacy = serde_json::to_value(&team).unwrap();
    assert!(legacy.get("accounts").is_none());
    assert!(
        serde_json::from_value::<Share>(legacy)
            .unwrap()
            .accounts
            .is_empty()
    );
    team.accounts = vec![
        state::Account {
            name: "成员".into(),
            password: Password::new("test-login-a"),
            writable: false,
        },
        state::Account {
            name: "编辑".into(),
            password: Password::new("test-login-b"),
            writable: true,
        },
    ];
    let mut other = team.clone();
    other.id = state::token();
    other.mode = Mode::Private;
    let mut cfg = Config {
        shares: vec![team.clone(), other.clone()],
        running: true,
        ..Default::default()
    };
    db.save(cfg.clone()).unwrap();
    let saved = fs::read_to_string(dir.join("shares.json")).unwrap();
    assert!(!saved.contains("test-login-"));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = Server::start(&rt, db.clone(), (Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let base = format!("http://{}/s/{}", server.addr, team.id);
    let protected = format!("http://{}/s/{}", server.addr, other.id);
    rt.block_on(async {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let post = |path: &str| {
            client
                .post(format!("{base}/{path}"))
                .header("X-RustShare", "1")
        };
        let auth = |user: &str, pw: &str| {
            post("access")
                .json(&json!({"user":user,"password":pw}))
                .send()
        };
        let write = |cookie: &str| {
            client
                .put(format!("{base}/upload?name=copy.txt"))
                .header("X-RustShare", "1")
                .header(h::COOKIE, cookie)
                .body("payload")
                .send()
        };
        let folder = |cookie: &str| post("folder?name=group").header(h::COOKIE, cookie).send();
        let sid = |res: reqwest::Response| {
            res.headers()[h::SET_COOKIE]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned()
        };
        let list = |cookie: &str| {
            client
                .get(format!("{base}/list"))
                .header(h::COOKIE, cookie)
                .send()
        };
        assert_eq!(list("").await.unwrap().status(), 200);
        assert_eq!(write("").await.unwrap().status(), 403);
        assert_eq!(folder("").await.unwrap().status(), 403);
        assert_eq!(auth("成员", "wrong").await.unwrap().status(), 401);
        let reader = sid(auth("成员", "test-login-a").await.unwrap());
        let writer = sid(auth("编辑", "test-login-b").await.unwrap());
        assert_eq!(write(&reader).await.unwrap().status(), 403);
        assert_eq!(folder(&reader).await.unwrap().status(), 403);
        assert_eq!(write(&writer).await.unwrap().status(), 200);
        assert_eq!(folder(&writer).await.unwrap().status(), 201);
        assert_eq!(folder(&writer).await.unwrap().status(), 409);
        assert_eq!(
            fs::read_to_string(root.join("copy.txt")).unwrap(),
            "payload"
        );
        for path in [
            "list",
            "file?path=a.txt",
            "file?path=a.txt&view=true",
            "archive",
        ] {
            let r = client
                .get(format!("{protected}/{path}"))
                .header(h::COOKIE, &writer)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 401);
        }
        assert_eq!(
            client
                .put(format!(
                    "{base}/upload?name=file.txt&subdir=group%2F..%2Fescape"
                ))
                .header("X-RustShare", "1")
                .header(h::COOKIE, &writer)
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
        assert!(!root.join("escape").exists());
        cfg.shares[0].mode = Mode::Private;
        cfg.shares[0].accounts[1].writable = false;
        db.save(cfg.clone()).unwrap();
        assert_eq!(list("").await.unwrap().status(), 401);
        assert_eq!(list(&writer).await.unwrap().status(), 200);
        assert_eq!(write(&writer).await.unwrap().status(), 403);
        assert_eq!(folder(&writer).await.unwrap().status(), 403);
        cfg.shares[0].accounts[0].writable = true;
        db.save(cfg.clone()).unwrap();
        assert_eq!(write(&reader).await.unwrap().status(), 200);
        cfg.shares[0].accounts[0].password = Password::new("updated-password");
        db.save(cfg.clone()).unwrap();
        assert_eq!(list(&reader).await.unwrap().status(), 401);
        let fresh = sid(auth("成员", "updated-password").await.unwrap());
        assert_eq!(
            post("logout")
                .header(h::COOKIE, &fresh)
                .send()
                .await
                .unwrap()
                .status(),
            204
        );
        assert_eq!(list(&fresh).await.unwrap().status(), 401);
        cfg.shares[0].accounts.pop();
        db.save(cfg.clone()).unwrap();
        assert_eq!(list(&writer).await.unwrap().status(), 401);
    });
    drop(server);
    drop(rt);
    drop(db);
    let loaded = Store::load(dir).unwrap();
    let persisted = loaded.config.read().unwrap();
    assert_eq!(persisted.shares[0].mode, Mode::Private);
    assert!(persisted.shares[0].account("成员").unwrap().writable);
}

#[test]
fn bind_error_reports_privileged_and_busy_ports() {
    use crate::language::Language;
    use std::io::{Error, ErrorKind};

    let addr = SocketAddr::from(([192, 168, 100, 101], 80));
    let denied = Error::new(
        ErrorKind::PermissionDenied,
        "Permission denied (os error 13)",
    );
    for lang in [Language::Zh, Language::En, Language::Ja, Language::Ko] {
        let msg = super::bind_error(lang, addr, &denied);
        assert!(msg.contains("80") && msg.contains("1024"), "{msg}");
        assert!(!msg.contains("os error 13"), "{msg}");
    }
    let busy = Error::new(ErrorKind::AddrInUse, "Address in use");
    let busy_msg = super::bind_error(Language::Zh, addr, &busy);
    assert!(busy_msg.contains("已被占用"), "{busy_msg}");
}
