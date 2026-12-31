use super::*;
use axum::{body::Bytes, http::Method};
use futures_util::stream;
use std::{
    fs::File,
    io::{self, BufWriter, Read, Write},
};
use tokio::sync::mpsc;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const CHUNK: usize = 128 * 1024;

pub(super) async fn download(
    State(site): State<Site>,
    Path(route): Path<ShareRoute>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<Params>,
    method: Method,
) -> Api<Response> {
    let grant = Arc::new(site.check(&route, &headers)?);
    if grant.mode == Mode::Inbox {
        return Err(DENY);
    }
    let permit = site
        .store
        .archives
        .clone()
        .try_acquire_owned()
        .map_err(|_| BUSY)?;
    // Check that the requested directory can be opened before sending ZIP headers.
    let (grant, path, mut folder) = tokio::task::spawn_blocking(move || {
        let (folder, _) = files::directory(&grant.share, &query.path)?;
        Some((grant, query.path, folder))
    })
    .await
    .map_err(|_| MISSING)?
    .ok_or(MISSING)?;
    if !site.continuing(&grant) {
        return Err(LOCKED);
    }
    let share = &grant.share;
    // A share's display name can differ from the private directory on the host.
    if path.is_empty() {
        let name = share.display_name();
        folder.name = if files::valid_name(name) {
            name
        } else {
            "RustShare"
        }
        .to_owned();
    }
    let filename = format!("{}.zip", folder.name);
    let escaped = utf8_percent_encode(&filename, NON_ALPHANUMERIC);
    let response = Response::builder()
        .header(h::CONTENT_TYPE, "application/zip")
        .header(
            h::CONTENT_DISPOSITION,
            format!("attachment; filename*=UTF-8''{escaped}"),
        );
    if method == Method::HEAD {
        return response.body(Body::empty()).map_err(|_| MISSING);
    }
    let entry = if path.is_empty() {
        filename
    } else {
        format!("{path}.zip")
    };
    site.store
        .record(share, "下载", &entry, addr.ip(), grant.user.as_deref());

    // Bound the queued output so that a slow client also slows down the compressor.
    let (tx, rx) = mpsc::channel(2);
    let worker = {
        let site = site.clone();
        let grant = grant.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            pack(&grant.share, path, folder, ChannelWriter(&tx), || {
                !tx.is_closed() && site.continuing(&grant)
            })
        })
    };
    let chunks = stream::try_unfold((rx, worker), |(mut rx, worker)| async move {
        if let Some(chunk) = rx.recv().await {
            return Ok::<_, io::Error>(Some((chunk, (rx, worker))));
        }
        // An interrupted ZIP must fail the HTTP body, not end as a successful download.
        worker.await.map_err(io::Error::other)??;
        Ok(None)
    });
    let stream = chunks.map(move |chunk| {
        if site.continuing(&grant) {
            chunk
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    });
    response
        .body(Body::from_stream(stream))
        .map_err(|_| MISSING)
}

struct ChannelWriter<'a>(&'a mpsc::Sender<Bytes>);
impl Write for ChannelWriter<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0
            .blocking_send(Bytes::copy_from_slice(data))
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn options(item: &files::Item) -> SimpleFileOptions {
    let modified = chrono::DateTime::from_timestamp(item.mtime as i64, 0)
        .and_then(|time| {
            zip::DateTime::try_from(time.with_timezone(&chrono::Local).naive_local()).ok()
        })
        .unwrap_or_default();
    SimpleFileOptions::default().last_modified_time(modified)
}

fn pack(
    share: &Share,
    path: String,
    folder: files::Item,
    output: impl Write,
    active: impl Fn() -> bool,
) -> io::Result<()> {
    let mut zip = ZipWriter::new_stream(BufWriter::with_capacity(CHUNK, output));
    let mut buffer = vec![0; CHUNK];
    zip.add_directory(&folder.name, options(&folder))?;
    zip.flush()?;
    let mut pending = vec![(path, folder.name)];
    while let Some((dir, prefix)) = pending.pop() {
        if !active() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        // List and resolve through the same filters as the browser, including at each depth.
        let (_, items) = files::directory(share, &dir).ok_or(io::ErrorKind::NotFound)?;
        for item in items {
            if !active() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let rel = if dir.is_empty() {
                item.name.clone()
            } else {
                format!("{dir}/{}", item.name)
            };
            let name = format!("{prefix}/{}", item.name);
            if item.dir {
                zip.add_directory(&name, options(&item))?;
                pending.push((rel, name));
                continue;
            }
            let path = files::resolve(share, &rel).ok_or(io::ErrorKind::NotFound)?;
            let mut file = File::open(path)?;
            let mut remaining = file.metadata()?.len();
            // Allow for expansion of incompressible data close to the ZIP32 limit.
            let opts = options(&item)
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(1))
                .large_file(remaining >= u32::MAX as u64 - 16 * 1024 * 1024);
            zip.start_file(name, opts)?;
            while remaining > 0 {
                if !active() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let size = remaining.min(CHUNK as u64) as usize;
                file.read_exact(&mut buffer[..size])?;
                zip.write_all(&buffer[..size])?;
                remaining -= size as u64;
            }
        }
    }
    zip.finish()?.flush()
}
