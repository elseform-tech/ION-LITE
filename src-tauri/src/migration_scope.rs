//! Shared offline lab checks. Migration keeps the source frozen throughout
//! staging. Advisory locks cannot exclude writers that ignore them.
use serde_json::Value;
use std::collections::HashSet;
use std::{fs, os::unix::fs::MetadataExt, path::Path};

const INVALID: &str = "Use a private rehearsal directory with separate profile, closed source and workspace siblings.";

// Keep the public refusal uniform. Test captures identify the branch without paths.
#[track_caller]
fn invalid() -> &'static str {
    #[cfg(test)]
    eprintln!(
        "migration scope refusal at line {}",
        std::panic::Location::caller().line()
    );
    INVALID
}

#[track_caller]
fn invalid_io(_error: impl Into<std::io::Error>) -> &'static str {
    #[cfg(test)]
    eprintln!("OS error kind: {:?}", _error.into().kind());
    invalid()
}

fn canonical(path: &Path) -> Result<fs::Metadata, String> {
    if !path.is_absolute()
        || path
            .canonicalize()
            .map_err(|_e| invalid_io(_e))?
            .as_os_str()
            != path.as_os_str()
    {
        return Err(invalid().into());
    }
    path.symlink_metadata().map_err(|_e| invalid_io(_e).into())
}

pub(crate) fn validate_lab(home: &Path) -> Result<fs::Metadata, String> {
    let parent = home.parent().ok_or_else(|| invalid())?;
    let root = canonical(parent)?;
    let profile = canonical(home)?;
    let user = std::env::home_dir().and_then(|p| p.canonicalize().ok());
    if parent.parent().is_none()
        || !root.is_dir()
        || root.mode() & 0o7777 != 0o700
        || user.as_deref().is_some_and(|p| p.starts_with(parent))
        || !profile.is_dir()
        || home.ends_with(".ion-lite")
    {
        return Err(invalid().into());
    }

    Ok(profile)
}

#[cfg(all(
    unix,
    any(
        feature = "recovery-package",
        all(debug_assertions, any(test, ion_visual_oracle))
    )
))]
pub(crate) fn recovery_lab<'a>(home: &'a Path, custody: &Path) -> Result<&'a Path, String> {
    let lab = home.parent().ok_or("Missing rehearsal")?;
    if home != lab.join("profile") || custody.starts_with(lab.parent().ok_or("Missing output")?) {
        return Err("Expected disposable migration lab".into());
    }
    validate_lab(home)?;
    canonical(custody)?;
    Ok(lab)
}

pub(crate) fn validate(home: &Path, source: &Path, projects: &Value) -> Result<(), String> {
    let profile = validate_lab(home)?;
    let parent = home.parent().ok_or_else(|| invalid())?;
    if source.parent() != Some(parent) {
        return Err(invalid().into());
    }
    let input = canonical(source)?;
    if !input.is_file() || input.nlink() != 1 {
        return Err(invalid().into());
    }
    let file = fs::File::open(source).map_err(|_e| invalid_io(_e))?;
    file.try_lock().map_err(|_e| invalid_io(_e))?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut path = source.as_os_str().to_owned();
        path.push(suffix);
        if !matches!(fs::symlink_metadata(path), Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            return Err(invalid().into());
        }
    }

    let mut seen = HashSet::from([(profile.dev(), profile.ino())]);
    // A case-insensitive volume can resolve another spelling to the same inode.
    const RESERVED: [&str; 2] = ["journal", "recovery"];
    for name in RESERVED {
        match fs::symlink_metadata(parent.join(name)) {
            Ok(dir) if dir.is_dir() => {
                seen.insert((dir.dev(), dir.ino()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(invalid().into()),
        }
    }
    for project in projects.as_array().ok_or_else(|| invalid())? {
        let cwd = Path::new(project["cwd"].as_str().ok_or_else(|| invalid())?);
        if cwd.parent() != Some(parent)
            || cwd
                .file_name()
                .is_some_and(|name| RESERVED.iter().any(|key| name.eq_ignore_ascii_case(key)))
        {
            return Err(invalid().into());
        }
        let workspace = canonical(cwd)?;
        if !workspace.is_dir() || !seen.insert((workspace.dev(), workspace.ino())) {
            return Err(invalid().into());
        }
    }
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn migration_scope_rejects_aliases_live_sources_and_escapes() {
    use serde_json::json;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(uuid::Uuid::new_v4().to_string());
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let home = root.join("profile");
    let source = root.join("closed.sqlite3");
    let cwd = root.join("work");
    fs::create_dir(&home).unwrap();
    fs::create_dir(&cwd).unwrap();
    fs::write(&source, b"fixture").unwrap();
    let projects = json!([{"cwd":cwd}]);
    validate(&home, &source, &projects).unwrap();
    for name in ["journal", "recovery", "JoUrNaL", "RECOVERY"] {
        let reserved = root.join(name);
        fs::create_dir(&reserved).unwrap();
        validate(&home, &source, &projects).unwrap();
        let other = root.join("other");
        symlink(&reserved, &other).unwrap();
        for path in [&reserved, &other, &cwd.join("..").join(name)] {
            assert!(validate(&home, &source, &json!([{"cwd":path}])).is_err());
        }
        fs::remove_file(other).unwrap();
        fs::remove_dir(reserved).unwrap();
    }
    let alias = root.join("alias");
    symlink(&cwd, &alias).unwrap();
    for path in [&alias, &home, &root, &cwd.join("../work"), &source] {
        assert!(validate(&home, &source, &json!([{"cwd":path}])).is_err());
    }
    assert!(validate(&home, &source, &json!([{"cwd":cwd},{"cwd":cwd}])).is_err());
    let link = root.join("linked");
    symlink(&source, &link).unwrap();
    assert!(validate(&home, &link, &projects).is_err());
    let hard = root.join("copy");
    fs::hard_link(&source, &hard).unwrap();
    assert!(validate(&home, &source, &projects).is_err());
    fs::remove_file(hard).unwrap();
    let file = fs::File::open(&source).unwrap();
    file.try_lock().unwrap();
    assert!(validate(&home, &source, &projects).is_err());
    drop(file);
    let wal = root.join("closed.sqlite3-wal");
    fs::write(&wal, b"").unwrap();
    assert!(validate(&home, &source, &projects).is_err());
    fs::remove_file(wal).unwrap();
    validate(&home, &source, &projects).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(validate(&home, &source, &projects).is_err());
    fs::remove_dir_all(root).unwrap();
}
