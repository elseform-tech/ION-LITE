use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};
use tauri::http::Response;

const MAX_RESPONSE: u64 = 64 * 1024 * 1024;
const DENIED: &str = "Choose a regular, non-sensitive file inside this project.";

#[cfg(unix)]
fn open(cwd: &str, path: &str) -> Option<(PathBuf, File)> {
    use regex::Regex;
    use rustix::fs::{Mode, OFlags, openat};
    use std::{
        os::unix::fs::MetadataExt,
        path::{Component, Path},
        sync::LazyLock,
    };
    static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\.|(?:^|[._-])(?:credentials?|secrets?|tokens?|passwords?|auth|id_rsa|id_ed25519|id_ecdsa|id_dsa|api[_-]?keys?)(?:[._-]|$)|\.(?:pem|key|p12|pfx|jks|kdbx|env|keystore)$"
    ).unwrap()
    });
    let root = Path::new(cwd);
    if !root.is_absolute() || root.parent().is_none() || root.canonicalize().ok()? != root {
        return None;
    }
    let target = root.join(path);
    let relative = target.strip_prefix(root).ok()?;
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return None;
        };
        if SENSITIVE.is_match(name.to_str()?) {
            return None;
        }
    }
    // Pin each directory while opening its child. Never reopen a validated path for preview.
    let mut handle = File::open("/").ok()?;
    let mut parts = target.strip_prefix("/").ok()?.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return None;
        };
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if parts.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        handle = openat(&handle, name, flags, Mode::empty()).ok()?.into();
    }
    let metadata = handle.metadata().ok()?;
    (metadata.is_file() && metadata.nlink() == 1).then_some((target, handle))
}

#[cfg(not(unix))]
fn open(_: &str, _: &str) -> Option<(PathBuf, File)> {
    None
}

pub fn file(cwd: &str, path: &str) -> Result<PathBuf, String> {
    open(cwd, path)
        .map(|(path, _)| path)
        .ok_or_else(|| DENIED.into())
}

fn mime(ext: &str, b: &[u8]) -> Option<&'static str> {
    let riff = b.starts_with(b"RIFF");
    let ftyp = b.get(4..8) == Some(b"ftyp");
    Some(match ext {
        "png" if b.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
        "jpeg" | "jpg" if b.starts_with(b"\xff\xd8\xff") => "image/jpeg",
        "gif" if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") => "image/gif",
        "webp" if riff && b.get(8..12) == Some(b"WEBP") => "image/webp",
        "avif" if ftyp && matches!(b.get(8..12), Some(b"avif" | b"avis")) => "image/avif",
        "wav" if riff && b.get(8..12) == Some(b"WAVE") => "audio/wav",
        "mp3" if b.starts_with(b"ID3") || matches!(b, [255, 224..=255, ..]) => "audio/mpeg",
        "flac" if b.starts_with(b"fLaC") => "audio/flac",
        "ogg" | "opus" if b.starts_with(b"OggS") => "audio/ogg",
        "webm" if b.starts_with(b"\x1aE\xdf\xa3") => "video/webm",
        "m4a" if ftyp => "audio/mp4",
        "mp4" | "m4v" if ftyp => "video/mp4",
        "mov" if ftyp => "video/quicktime",
        _ => return None,
    })
}

fn bounds(range: &str, size: u64) -> Option<(u64, u64)> {
    let (unit, spec) = range.split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") || !spec.bytes().all(|c| c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let start = if first.is_empty() {
        size.saturating_sub(last.parse().ok()?)
    } else {
        first.parse().ok()?
    };
    let end = if first.is_empty() || last.is_empty() {
        size - 1
    } else {
        last.parse::<u64>().ok()?.min(size - 1)
    };
    (start <= end).then_some((start, end))
}

pub fn serve(cwd: &str, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    preview(cwd, path, range).unwrap_or_else(|| {
        Response::builder()
            .status(404)
            .header("Cache-Control", "no-store")
            .body(vec![])
            .unwrap()
    })
}

fn preview(cwd: &str, path: &str, range: Option<&str>) -> Option<Response<Vec<u8>>> {
    let (path, mut handle) = open(cwd, path)?;
    let size = handle.metadata().ok()?.len();
    let mut magic = [0; 16];
    let head = &mut magic[..size.min(16) as usize];
    handle.read_exact(head).ok()?;
    let kind = mime(&path.extension()?.to_str()?.to_ascii_lowercase(), head)?;
    let mut response = Response::builder()
        .header("Content-Type", kind)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'none'; sandbox")
        .header("Accept-Ranges", "bytes");
    let (start, end) = if let Some(spec) = range {
        let Some((start, end)) = bounds(spec, size) else {
            return response
                .status(416)
                .header("Content-Range", format!("bytes */{size}"))
                .body(vec![])
                .ok();
        };
        response = response
            .status(206)
            .header("Content-Range", format!("bytes {start}-{end}/{size}"));
        (start, end)
    } else {
        (0, size - 1)
    };
    let len = end - start + 1;
    // Tauri buffers the response. Larger media needs bounded range requests.
    if len > MAX_RESPONSE {
        return Response::builder()
            .status(413)
            .header("Cache-Control", "no-store")
            .header("Accept-Ranges", "bytes")
            .body(vec![])
            .ok();
    }
    let mut body = Vec::new();
    body.try_reserve_exact(len.try_into().ok()?).ok()?;
    handle.seek(SeekFrom::Start(start)).ok()?;
    handle.take(len).read_to_end(&mut body).ok()?;
    if body.len() as u64 != len {
        return None;
    }
    response.header("Content-Length", len).body(body).ok()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn confines_project_files() {
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(uuid::Uuid::new_v4().to_string());
        let root = base.join("work");
        fs::create_dir_all(&root).unwrap();
        let cwd = root.to_str().unwrap();
        let note = root.join("note.md");
        fs::write(&note, "notes").unwrap();
        assert_eq!(file(cwd, "note.md").unwrap(), note);
        assert_eq!(file(cwd, note.to_str().unwrap()).unwrap(), note);
        let outside = base.join("outside");
        fs::write(&outside, "notes").unwrap();
        symlink(&outside, root.join("link")).unwrap();
        symlink(&base, root.join("dir")).unwrap();
        fs::hard_link(&outside, root.join("hard")).unwrap();
        for name in [
            ".env",
            "credentials.json",
            "private.key",
            "prod-API_KEY.txt",
        ] {
            fs::write(root.join(name), "secret").unwrap();
            assert!(file(cwd, name).is_err());
        }
        for name in [
            ".",
            "",
            "link",
            "dir/outside",
            "hard",
            "../work/note.md",
            outside.to_str().unwrap(),
            "missing",
            "note.md\0",
        ] {
            assert!(file(cwd, name).is_err(), "{name}");
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn serves_only_matching_media_and_single_ranges() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let cwd = root.to_str().unwrap();
        let name = "movie #1.MP4";
        let bytes = b"0000ftypisom";
        fs::write(root.join(name), bytes).unwrap();
        let response = serve(cwd, name, None);
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "video/mp4");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert_eq!(response.body().as_slice(), bytes);
        for (spec, start, end) in [("5-7", 5, 7), ("9-", 9, 11), ("-4", 8, 11), ("0-99", 0, 11)] {
            let response = serve(cwd, name, Some(&format!("bytes={spec}")));
            assert_eq!(response.status(), 206);
            assert_eq!(
                response.headers()["content-range"],
                format!("bytes {start}-{end}/12")
            );
            assert_eq!(response.body().as_slice(), &bytes[start..=end]);
        }
        for spec in ["12-", "4-3", "-0", "-", "invalid", "0-1,4-5", "+1-2"] {
            let response = serve(cwd, name, Some(&format!("bytes={spec}")));
            assert_eq!(response.status(), 416);
            assert_eq!(response.headers()["content-range"], "bytes */12");
        }
        File::options()
            .write(true)
            .open(root.join(name))
            .unwrap()
            .set_len(MAX_RESPONSE + 1)
            .unwrap();
        assert_eq!(serve(cwd, name, None).status(), 413);
        assert_eq!(serve(cwd, name, Some("bytes=0-")).status(), 413);
        assert_eq!(
            serve(cwd, name, Some("bytes=0-11")).body().as_slice(),
            bytes
        );
        for name in ["unsafe.png", "unsafe.svg", "unsafe.html", "unsafe.js"] {
            fs::write(root.join(name), "<svg onload='alert()'/>").unwrap();
            assert_eq!(serve(cwd, name, None).status(), 404);
        }
        fs::remove_dir_all(root).unwrap();
    }
}
