use crate::{
    files,
    state::{self, Mode, Share, Shared, now},
};
use axum::{
    Json, Router,
    body::Body,
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, Request, StatusCode, header as h},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use futures_util::StreamExt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::io::ReaderStream;

mod archive;

type ErrMsg = (StatusCode, &'static str);
type Api<T> = Result<T, ErrMsg>;
const SHARE_PAGE: Html<&str> = Html(include_str!("../web/index.html"));
const GONE: ErrMsg = (StatusCode::GONE, "分享已暂停、过期或被移除");
const MISSING: ErrMsg = (StatusCode::NOT_FOUND, "文件不存在，或无法访问此路径");
const DENY: ErrMsg = (StatusCode::FORBIDDEN, "此分享未开放该操作");
const LOCKED: ErrMsg = (StatusCode::UNAUTHORIZED, "请输入访问密码");
const BUSY: ErrMsg = (StatusCode::TOO_MANY_REQUESTS, "请求较多，请稍后再试");
const DISK: ErrMsg = (
    StatusCode::INSUFFICIENT_STORAGE,
    "写入失败，请检查电脑磁盘空间和目录权限",
);

#[derive(Clone)]
struct Site {
    store: Shared,
    online: Arc<AtomicBool>,
}

// Both routes resolve an explicit share, never a path on the host.
#[derive(Deserialize)]
struct ShareRoute {
    #[serde(default)]
    id: String,
    #[serde(default)]
    alias: String,
}
impl ShareRoute {
    fn matches(&self, s: &Share) -> bool {
        s.active()
            && if self.id.is_empty() {
                s.link_alias() == Some(&self.alias)
            } else {
                s.id == self.id
            }
    }
    fn cookie_path(&self, share: &Share) -> String {
        if self.id.is_empty() {
            format!(
                "{}/",
                utf8_percent_encode(&share.link_path(), percent_encoding::CONTROLS)
            )
        } else {
            format!("/s/{}/", share.id)
        }
    }
}
// Identity is bound to the server-side session. A request never supplies its own role.
struct Grant {
    share: Share,
    mode: Mode,
    user: Option<String>,
    session: Option<String>,
}
fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(h::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| part.trim().strip_prefix("rs_session="))
}
impl Site {
    fn identity(&self, share: &Share, sid: Option<&str>) -> Api<(Mode, Option<String>)> {
        if let Some(sid) = sid {
            let auth = self.store.access.lock().unwrap();
            if let Some(session) = auth.sessions.get(sid)
                && session.share == share.id
                && session.expires > now()
            {
                if let Some(name) = session.user.as_deref() {
                    let account = share.account(name).ok_or(LOCKED)?;
                    let mode = if account.writable {
                        Mode::Exchange
                    } else {
                        Mode::Read
                    };
                    return Ok((mode, Some(name.to_owned())));
                }
                if share.mode != Mode::Private && share.password.is_some() {
                    return Ok((share.mode, None));
                }
            }
            return Err(LOCKED);
        }
        if share.mode == Mode::Private || share.password.is_some() {
            return Err(LOCKED);
        }
        Ok((share.mode, None))
    }
    fn continuing(&self, original: &Grant) -> bool {
        self.online.load(Ordering::Relaxed)
            && self.store.config.read().unwrap().shares.iter().any(|s| {
                s.id == original.share.id
                    && s.active()
                    && s.alias == original.share.alias
                    && self
                        .identity(s, original.session.as_deref())
                        .is_ok_and(|(mode, user)| mode == original.mode && user == original.user)
            })
    }
    fn share(&self, route: &ShareRoute) -> Api<Share> {
        if !self.online.load(Ordering::Relaxed) {
            return Err(GONE);
        }
        self.store
            .config
            .read()
            .unwrap()
            .shares
            .iter()
            .find(|s| route.matches(s))
            .cloned()
            .ok_or(GONE)
    }
    fn check(&self, route: &ShareRoute, headers: &HeaderMap) -> Api<Grant> {
        if !self.online.load(Ordering::Relaxed) {
            return Err(GONE);
        }
        let cfg = self.store.config.read().unwrap();
        let share = cfg.shares.iter().find(|s| route.matches(s)).ok_or(GONE)?;
        let session = cookie(headers);
        let (mode, user) = self.identity(share, session)?;
        Ok(Grant {
            share: share.clone(),
            mode,
            user,
            session: session.map(str::to_owned),
        })
    }
}

pub struct Server {
    #[cfg(any(not(target_os = "linux"), test))]
    pub addr: SocketAddr,
    online: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}
pub(crate) fn bind_error(
    lang: crate::language::Language,
    addr: SocketAddr,
    e: &std::io::Error,
) -> String {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => lang.with(
            "端口 {} 已被占用，请在网络设置中更换端口，或先关闭占用它的程序。",
            addr.port(),
        ),
        std::io::ErrorKind::PermissionDenied => lang.with(
            "无权限监听端口 {}，请改用 1024 到 65535 之间的端口（如 8787）。",
            addr.port(),
        ),
        _ => format!(
            "{} {e}",
            lang.with("无法监听 {}，请检查网卡或更换端口。", addr)
        ),
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn check_privileged_port(
    lang: crate::language::Language,
    addr: SocketAddr,
) -> Result<(), String> {
    if addr.port() >= 1024 {
        return Ok(());
    }
    match TcpListener::bind(addr) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            Err(bind_error(lang, addr, &e))
        }
        Err(_) => Ok(()),
    }
}

impl Server {
    pub fn start(
        rt: &tokio::runtime::Runtime,
        store: Shared,
        addr: SocketAddr,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind(addr)
            .map_err(|e| bind_error(store.config.read().unwrap().language, addr, &e))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let _guard = rt.enter();
        let socket = tokio::net::TcpListener::from_std(listener).map_err(|e| e.to_string())?;
        let online = Arc::new(AtomicBool::new(true));
        let site = Site {
            store,
            online: online.clone(),
        };
        let api = Router::new()
            .route("/list", get(list))
            .route("/signin", get(signin))
            .route("/logout", post(logout))
            .route("/folder", post(folder))
            .route("/access", post(access).layer(DefaultBodyLimit::max(2048)))
            .route("/file", get(download))
            .route("/archive", get(archive::download))
            .route("/upload", put(upload));
        let app = Router::new()
            .route("/", get(async || Html(include_str!("../web/home.html"))))
            .route("/catalog.json", get(catalog))
            .route(
                "/assets/language.js",
                get(async || {
                    (
                        [(h::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                        include_str!("../web/language.js"),
                    )
                }),
            )
            .route("/reader/{file}", get(reader))
            .route("/s/{id}", get(page))
            .route("/s/{id}/", get(page))
            .nest("/s/{id}", api.clone())
            .route("/{alias}", get(page))
            .route("/{alias}/", get(page))
            .nest("/{alias}", api)
            .layer(middleware::from_fn_with_state((addr, site.clone()), guard))
            .with_state(site);
        let task = rt.spawn(async move {
            let _ = axum::serve(
                socket,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        Ok(Self {
            #[cfg(any(not(target_os = "linux"), test))]
            addr,
            online,
            task,
        })
    }
    pub fn alive(&self) -> bool {
        !self.task.is_finished()
    }
    fn cancel(&self) {
        self.online.store(false, Ordering::Relaxed);
        self.task.abort();
    }
    #[cfg(not(target_os = "linux"))]
    pub async fn stop(mut self) {
        self.cancel();
        // abort() only schedules cancellation. Join the listener task before
        // the desktop can bind this port again, without waiting for transfers.
        let _ = (&mut self.task).await;
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn allowed_host(host: &str, addr: SocketAddr) -> bool {
    if !addr.ip().is_unspecified()
        && (host == addr.to_string() || (addr.port() == 80 && host == addr.ip().to_string()))
    {
        return true;
    }
    let ip = match host.rsplit_once(':') {
        Some((ip, port)) => {
            if port.parse::<u16>().ok().filter(|&p| p > 0).is_none() {
                return false;
            }
            ip
        }
        None => host,
    };
    ip.parse::<Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() || ip.is_loopback())
}

async fn guard(
    State((addr, site)): State<(SocketAddr, Site)>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    request: Request<Body>,
    next: Next,
) -> Api<Response> {
    // A newly bound socket may exist briefly before the configuration is saved.
    if !site.online.load(Ordering::Relaxed) || !site.store.config.read().unwrap().running {
        return Err(GONE);
    }
    if !matches!(remote.ip(),IpAddr::V4(ip) if ip.is_private() || ip.is_loopback()) {
        return Err(DENY);
    }
    let host = request
        .headers()
        .get(h::HOST)
        .and_then(|x| x.to_str().ok())
        .unwrap_or("");
    if !allowed_host(host, addr) {
        return Err(DENY);
    }
    if request.method() != "GET" && request.method() != "HEAD" {
        let headers = request.headers();
        if !headers.contains_key("x-rustshare")
            || headers
                .get(h::ORIGIN)
                .is_some_and(|v| v.as_bytes() != format!("http://{host}").as_bytes())
        {
            return Err(DENY);
        }
    }
    let mut res = next.run(request).await;
    let h = res.headers_mut();
    h.insert(h::CACHE_CONTROL, "private, no-store".parse().unwrap());
    h.insert(h::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(h::REFERRER_POLICY, "no-referrer".parse().unwrap());
    h.insert(
        "cross-origin-resource-policy",
        "same-origin".parse().unwrap(),
    );
    h.insert(h::CONTENT_SECURITY_POLICY,
        "default-src 'none'; connect-src 'self'; img-src 'self' data: blob:; style-src 'unsafe-inline'; script-src 'self' 'unsafe-inline'; worker-src 'self'; font-src 'self' data: blob:; media-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'".parse().unwrap());
    Ok(res)
}
async fn catalog(State(site): State<Site>) -> Json<Vec<Value>> {
    let cfg = site.store.config.read().unwrap();
    let entries = cfg
        .shares
        .iter()
        .filter(|s| s.on_home())
        .map(|s| {
            json!({"name": s.display_name(), "path": s.link_path(), "mode": s.mode,
            "locked": s.password.is_some(), "expires": s.expires})
        })
        .collect();
    Json(entries)
}
async fn page(State(site): State<Site>, Path(route): Path<ShareRoute>) -> Response {
    let status = if site.share(&route).is_ok() {
        StatusCode::OK
    } else {
        GONE.0
    };
    (status, SHARE_PAGE).into_response()
}
async fn reader(Path(file): Path<String>) -> Api<Response> {
    let data: &'static [u8] = match file.as_str() {
        "pdf.mjs" => include_bytes!("../web/pdf/pdf.min.mjs.gz"),
        "worker.mjs" => include_bytes!("../web/pdf/pdf.worker.min.mjs.gz"),
        "LICENSE" => return Ok(include_str!("../web/pdf/LICENSE").into_response()),
        _ => return Err(MISSING),
    };
    Ok((
        [
            (h::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (h::CONTENT_ENCODING, "gzip"),
        ],
        data,
    )
        .into_response())
}
#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    user: String,
    password: String,
}
async fn signin(State(site): State<Site>, Path(route): Path<ShareRoute>) -> Api<Json<Value>> {
    let s = site.share(&route)?;
    Ok(Json(
        json!({"guest":s.mode!=Mode::Private,"locked":s.password.is_some(),"accounts":!s.accounts.is_empty()}),
    ))
}
fn revoke(site: &Site, id: &str, headers: &HeaderMap) {
    if let Some(sid) = cookie(headers) {
        let mut auth = site.store.access.lock().unwrap();
        if auth.sessions.get(sid).is_some_and(|s| s.share == id) {
            auth.sessions.remove(sid);
        }
    }
}
async fn logout(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    headers: HeaderMap,
) -> Api<Response> {
    let share = site.share(&route)?;
    revoke(&site, &share.id, &headers);
    let path = route.cookie_path(&share);
    let cookie = format!("rs_session=; Path={path}; HttpOnly; SameSite=Strict; Max-Age=0");
    Ok((StatusCode::NO_CONTENT, [(h::SET_COOKIE, cookie)]).into_response())
}
async fn access(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(ip): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Login>,
) -> Api<Response> {
    let share = site.share(&route)?;
    let id = share.id.clone();
    let user = (!body.user.trim().is_empty()).then(|| body.user.trim().to_owned());
    if user.is_none() && share.mode != Mode::Private && share.password.is_none() {
        return logout(State(site), Path(route), headers).await;
    }
    let _permit = site
        .store
        .logins
        .clone()
        .try_acquire_owned()
        .map_err(|_| BUSY)?;
    let key = (id.clone(), ip.ip());
    {
        let mut auth = site.store.access.lock().unwrap();
        auth.attempts.retain(|_, (expiry, _)| *expiry > now());
        let (_, n) = auth.attempts.entry(key.clone()).or_insert((now() + 60, 0));
        if *n >= 6 {
            return Err((BUSY.0, "尝试次数过多，请稍后重试"));
        }
        *n += 1;
    }
    let saved = share.credential(user.as_deref()).cloned();
    let password = saved.clone().unwrap_or(state::Password::dummy());
    if !tokio::task::spawn_blocking(move || password.matches(&body.password))
        .await
        .unwrap_or(false)
        || saved.is_none()
    {
        return Err((
            LOCKED.0,
            if user.is_some() {
                "用户名或密码不正确"
            } else {
                "密码不正确"
            },
        ));
    }
    let cfg = site.store.config.read().unwrap();
    if !cfg
        .shares
        .iter()
        .any(|s| s.id == id && route.matches(s) && s.credential(user.as_deref()) == saved.as_ref())
    {
        return Err(GONE);
    }
    revoke(&site, &id, &headers);
    let mut auth = site.store.access.lock().unwrap();
    auth.attempts.remove(&key);
    auth.sessions.retain(|_, s| s.expires > now());
    let sid = state::token();
    let path = route.cookie_path(&share);
    let cookie = format!("rs_session={sid}; Path={path}; HttpOnly; SameSite=Strict; Max-Age=43200");
    auth.sessions.insert(
        sid,
        state::Session {
            share: id,
            user,
            expires: now() + 43200,
        },
    );
    Ok((StatusCode::NO_CONTENT, [(h::SET_COOKIE, cookie)]).into_response())
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Params {
    path: String,
    subdir: String,
    name: String,
    owner: String,
    view: bool,
}

async fn list(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<Params>,
) -> Api<Json<Value>> {
    let grant = site.check(&route, &headers)?;
    let s = &grant.share;
    let items = if grant.mode == Mode::Inbox {
        if !query.path.is_empty() {
            return Err(DENY);
        }
        vec![]
    } else {
        let share = s.clone();
        let path = query.path.clone();
        tokio::task::spawn_blocking(move || files::list(&share, &path))
            .await
            .map_err(|_| MISSING)?
            .ok_or(MISSING)?
    };
    if !site.continuing(&grant) {
        return Err(LOCKED);
    }
    if !headers.contains_key("x-rustshare-refresh") {
        site.store
            .record(s, "访问", &query.path, addr.ip(), grant.user.as_deref());
    }
    Ok(Json(
        json!({"name":s.display_name(),"mode":grant.mode,"expires":s.expires,"maxMb":s.max_mb,"entries":items,
           "canArchive":grant.mode != Mode::Inbox && (s.folder || !query.path.is_empty()),
           "user":grant.user,"accounts":!s.accounts.is_empty(),"authenticated":grant.session.is_some()}),
    ))
}

fn byte_range(header: &str, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let start = if a.is_empty() {
        len.saturating_sub(b.parse().ok()?)
    } else {
        a.parse().ok()?
    };
    let end = if b.is_empty() || a.is_empty() {
        len - 1
    } else {
        b.parse::<u64>().ok()?.min(len - 1)
    };
    (start <= end).then_some((start, end))
}

async fn download(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<Params>,
    method: axum::http::Method,
) -> Api<Response> {
    let grant = match site.check(&route, &headers) {
        // Let recipients sign in on a direct link. API and preview requests keep
        // the plain error, and the subsequent download still needs a valid session.
        Err(LOCKED)
            if method == axum::http::Method::GET
                && !query.view
                && headers
                    .get(h::ACCEPT)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.contains("text/html")) =>
        {
            return Ok((LOCKED.0, SHARE_PAGE).into_response());
        }
        result => result?,
    };
    let s = &grant.share;
    if grant.mode == Mode::Inbox {
        return Err(DENY);
    }
    let path = files::resolve(s, &query.path)
        .filter(|p| p.is_file())
        .ok_or(MISSING)?;
    let mut file = tokio::fs::File::open(&path).await.map_err(|_| MISSING)?;
    let len = file.metadata().await.map_err(|_| MISSING)?.len();
    let mut builder = Response::builder().header(h::ACCEPT_RANGES, "bytes");
    let (offset, amount) = if let Some(range) = headers.get(h::RANGE) {
        let Some((a, b)) = byte_range(range.to_str().unwrap_or_default(), len) else {
            return Ok((
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(h::CONTENT_RANGE, format!("bytes */{len}"))],
            )
                .into_response());
        };
        builder = builder
            .status(StatusCode::PARTIAL_CONTENT)
            .header(h::CONTENT_RANGE, format!("bytes {a}-{b}/{len}"));
        file.seek(std::io::SeekFrom::Start(a))
            .await
            .map_err(|_| MISSING)?;
        (a, b - a + 1)
    } else {
        (0, len)
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let safe = matches!(
        mime.as_ref(),
        "image/jpeg"
            | "image/png"
            | "image/webp"
            | "image/gif"
            | "image/avif"
            | "image/bmp"
            | "application/pdf"
            | "audio/mpeg"
            | "audio/mp4"
            | "audio/ogg"
            | "audio/wav"
            | "audio/x-wav"
            | "audio/flac"
            | "audio/x-m4a"
            | "audio/m4a"
            | "video/mp4"
            | "video/webm"
            | "video/ogg"
            | "video/quicktime"
    );
    let inline = query.view && safe;
    let kind = if inline { "inline" } else { "attachment" };
    let file_name = files::label(&path);
    let escaped = utf8_percent_encode(&file_name, NON_ALPHANUMERIC);
    builder = builder
        .header(
            h::CONTENT_TYPE,
            if inline {
                mime.as_ref()
            } else {
                "application/octet-stream"
            },
        )
        .header(h::CONTENT_LENGTH, amount)
        .header(
            h::CONTENT_DISPOSITION,
            format!("{kind}; filename*=UTF-8''{escaped}"),
        );
    if offset == 0 && method != "HEAD" {
        site.store.record(
            s,
            if inline { "预览" } else { "下载" },
            &query.path,
            addr.ip(),
            grant.user.as_deref(),
        );
    }
    let stream = ReaderStream::with_capacity(file.take(amount), 128 * 1024)
        .take_while(move |_| std::future::ready(site.continuing(&grant)));
    builder.body(Body::from_stream(stream)).map_err(|_| MISSING)
}

async fn folder(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<Params>,
) -> Api<StatusCode> {
    let grant = site.check(&route, &headers)?;
    if grant.mode != Mode::Exchange || !grant.share.folder {
        return Err(DENY);
    }
    if !files::upload_name(&q.name) {
        return Err((StatusCode::BAD_REQUEST, "请填写有效的目录名"));
    }
    let dir = files::resolve(&grant.share, &q.path)
        .filter(|p| p.is_dir())
        .ok_or(MISSING)?;
    if !site.continuing(&grant) {
        return Err(DENY);
    }
    std::fs::create_dir(dir.join(&q.name)).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => (StatusCode::CONFLICT, "已有同名文件或目录"),
        _ => DISK,
    })?;
    let entry = if q.path.is_empty() {
        q.name
    } else {
        format!("{}/{}", q.path, q.name)
    };
    site.store.record(
        &grant.share,
        "建目录",
        &entry,
        addr.ip(),
        grant.user.as_deref(),
    );
    Ok(StatusCode::CREATED)
}
async fn upload(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<Params>,
    body: Body,
) -> Api<Json<Value>> {
    let grant = site.check(&route, &headers)?;
    let share = &grant.share;
    if !matches!(grant.mode, Mode::Inbox | Mode::Exchange) || !share.folder {
        return Err(DENY);
    }
    if !files::upload_name(&q.name) {
        return Err((StatusCode::BAD_REQUEST, "文件名无效或不允许上传快捷方式"));
    }
    let _permit = site.store.uploads.try_acquire().map_err(|_| BUSY)?;
    let limit = share.max_mb.saturating_mul(1024 * 1024);
    let too_large = (StatusCode::PAYLOAD_TOO_LARGE, "文件超过单个文件大小上限");
    if headers
        .get(h::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|n| n > limit)
    {
        return Err(too_large);
    }
    let rel = match grant.mode {
        Mode::Read | Mode::Private => return Err(DENY),
        Mode::Inbox => {
            if !q.path.is_empty() || !q.subdir.is_empty() {
                return Err(DENY);
            }
            files::inbox_dir(share, q.owner.trim()).ok_or((
                StatusCode::BAD_REQUEST,
                "请填写有效的提交人姓名，最多 48 个字符",
            ))?;
            q.owner.trim().to_owned()
        }
        Mode::Exchange => files::upload_dir(share, &q.path, &q.subdir).ok_or(MISSING)?,
    };
    let dest = files::resolve(share, &rel)
        .filter(|p| p.is_dir())
        .ok_or(MISSING)?;
    let temp = tempfile::Builder::new()
        .prefix(".rustshare-")
        .tempfile_in(&dest)
        .map_err(|_| DISK)?;
    let file = temp.as_file().try_clone().map_err(|_| DISK)?;
    let mut out = tokio::io::BufWriter::with_capacity(128 * 1024, tokio::fs::File::from_std(file));
    let mut stream = body.into_data_stream();
    let mut written = 0u64;
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(60), stream.next())
        .await
        .map_err(|_| (StatusCode::REQUEST_TIMEOUT, "上传超时"))?
    {
        let chunk = chunk.map_err(|_| (StatusCode::BAD_REQUEST, "上传中断"))?;
        if !site.continuing(&grant) {
            return Err(GONE);
        }
        written += chunk.len() as u64;
        if written > limit {
            return Err(too_large);
        }
        out.write_all(&chunk).await.map_err(|_| DISK)?;
    }
    out.flush().await.map_err(|_| DISK)?;
    drop(out);
    let current = site.check(&route, &headers)?;
    if current.share.id != grant.share.id
        || current.mode != grant.mode
        || current.user != grant.user
        || current.share.max_mb.saturating_mul(1024 * 1024) < written
    {
        return Err(DENY);
    }
    if files::resolve(share, &rel).as_ref() != Some(&dest) {
        return Err(MISSING);
    }
    let saved = files::complete(temp, &dest, &q.name).map_err(|_| DISK)?;
    let msg = if rel.is_empty() {
        saved.clone()
    } else {
        format!("{rel}/{saved}")
    };
    site.store
        .record(share, "上传", &msg, addr.ip(), grant.user.as_deref());
    Ok(Json(json!({"saved":saved,"size":written})))
}

#[cfg(test)]
mod tests;
