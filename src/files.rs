use crate::state::{Share, overlaps};
use serde::Serialize;
use std::{
    fs::{self, Metadata},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn valid_name(name: &str) -> bool {
    if name.is_empty()
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.encode_utf16().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:?*\"<>|".contains(c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "NUL" | "CON" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    })
}
pub fn upload_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    valid_name(name)
        && !matches!(lower.as_str(), "desktop.ini" | "autorun.inf" | "thumbs.db")
        && !matches!(
            lower.rsplit('.').next(),
            Some("lnk" | "url" | "scf" | "library-ms" | "search-ms")
        )
}
fn allowed(meta: &Metadata) -> bool {
    if !meta.is_file() && !meta.is_dir() {
        return false;
    }
    #[cfg(target_os = "linux")]
    if crate::linux::is_config_dir(meta) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Hidden, system and all reparse points, including junctions.
        if meta.file_attributes() & (2 | 4 | 1024) != 0 {
            return false;
        }
    }
    !meta.is_symlink()
}
pub fn prepare(
    paths: &[PathBuf],
    private: &Path,
    lang: crate::language::Language,
) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Err("请选择要共享的文件或目录".into());
    }
    let mut output = vec![];
    let mut names = std::collections::HashSet::new();
    for p in paths {
        let name = label(p);
        if !valid_name(&name) || !fs::symlink_metadata(p).is_ok_and(|m| allowed(&m)) {
            return Err(lang.with(
                "无法共享「{}」，请选普通文件或文件夹，避开隐藏项和链接。",
                name,
            ));
        }
        if !names.insert(name.to_lowercase()) {
            return Err("同组项目不能重名，请分开分享。".into());
        }
        let path = dunce::canonicalize(p).map_err(|e| e.to_string())?;
        if overlaps(&path, private) || path.parent().is_none() {
            return Err("请选更具体的目录，不能包含配置目录或整个磁盘。".into());
        }
        output.push(path);
    }
    Ok(output)
}

// An empty relative path designates the root. File collections have a synthetic root.
pub fn resolve(s: &Share, rel: &str) -> Option<PathBuf> {
    let mut parts = rel.split('/').filter(|_| !rel.is_empty());
    let root = if s.folder {
        s.root()
    } else {
        let first = parts.next()?;
        s.paths.iter().find(|p| label(p) == first)?.as_path()
    };
    let meta = fs::symlink_metadata(root).ok()?;
    if !allowed(&meta) || (s.folder && !meta.is_dir()) || dunce::canonicalize(root).ok()? != root {
        return None;
    }
    let mut p = root.to_path_buf();
    for part in parts {
        if !valid_name(part) {
            return None;
        }
        p.push(part);
        if !allowed(&fs::symlink_metadata(&p).ok()?) {
            return None;
        }
    }
    let canonical = dunce::canonicalize(&p).ok()?;
    if !canonical.starts_with(root) || canonical != p {
        return None;
    }
    Some(p)
}

#[derive(Serialize)]
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: u64,
}
fn describe(p: &Path) -> Option<Item> {
    let name = label(p);
    let meta = fs::symlink_metadata(p).ok()?;
    if !valid_name(&name) || !allowed(&meta) {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some(Item {
        name,
        dir: meta.is_dir(),
        size: meta.len(),
        mtime,
    })
}

// Archives consume the same filtered entries as the browser, one at a time.
pub fn directory(s: &Share, rel: &str) -> Option<(Item, impl Iterator<Item = Item>)> {
    let path = resolve(s, rel)?;
    let folder = describe(&path)?;
    let entries = fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|e| describe(&e.path()));
    Some((folder, entries))
}

pub fn list(s: &Share, rel: &str) -> Option<Vec<Item>> {
    if !s.folder && rel.is_empty() {
        let items: Vec<_> = s
            .paths
            .iter()
            .filter(|p| resolve(s, &label(p)).is_some())
            .filter_map(|p| describe(p))
            .collect();
        return (!items.is_empty()).then_some(items);
    }
    Some(directory(s, rel)?.1.collect())
}

pub fn inbox_dir(s: &Share, owner: &str) -> Option<PathBuf> {
    if !valid_name(owner) || owner.chars().count() > 48 {
        return None;
    }
    let path = resolve(s, "")?.join(owner);
    if let Err(e) = fs::create_dir(&path)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return None;
    }
    resolve(s, owner).filter(|p| p.is_dir())
}

// The browser supplies a relative folder for each file from a directory picker.
// Validate all components and re-check every created directory before descending.
pub fn upload_dir(s: &Share, base: &str, subdir: &str) -> Option<String> {
    let mut rel = base.to_owned();
    if subdir.is_empty() {
        return Some(rel);
    }
    if subdir.len() > 2048 || subdir.split('/').count() > 64 || !subdir.split('/').all(upload_name)
    {
        return None;
    }
    let mut parent = resolve(s, base).filter(|p| p.is_dir())?;
    for name in subdir.split('/') {
        if let Err(e) = fs::create_dir(parent.join(name))
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return None;
        }
        if !rel.is_empty() {
            rel.push('/')
        }
        rel.push_str(name);
        parent = resolve(s, &rel).filter(|p| p.is_dir())?;
    }
    Some(rel)
}

pub fn complete(
    mut temp: tempfile::NamedTempFile,
    dir: &Path,
    name: &str,
) -> std::io::Result<String> {
    let file = Path::new(name);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let suffix = file
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for n in 0..10000 {
        let dest = if n == 0 {
            name.into()
        } else {
            format!("{stem} ({n}){suffix}")
        };
        match temp.persist_noclobber(dir.join(&dest)) {
            Ok(_) => return Ok(dest),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => temp = err.file,
            Err(err) => return Err(err.error),
        }
    }
    Err(std::io::Error::other("同名文件过多"))
}
