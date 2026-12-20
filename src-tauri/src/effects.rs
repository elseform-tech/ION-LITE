//! Offline operator commands. Never start a webview, provider or tool server.
use crate::migration_scope;
use ion_storage::v3::{
    Source, activation, deletion, desktop_read,
    recovery::{self, custody},
};
use serde_json::json;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::{
    env, fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    time::{Duration, SystemTime},
};

pub struct Lab {
    pub home: PathBuf,
    pub path: PathBuf,
    pub custody: PathBuf,
}

impl Lab {
    pub fn from_env() -> Result<Self, String> {
        let required = |key| {
            env::var_os(key)
                .map(PathBuf::from)
                .ok_or("Missing rehearsal input")
        };
        let home = required("ION_HOME")?;
        let path = required("ION_V3_MIGRATE_FROM")?;
        let custody = required("ION_RECOVERY_CUSTODY")?;
        let lab = home.parent().ok_or("Missing lab")?;
        if env::var("ION_V3_SANDBOX").as_deref() != Ok("1")
            || home != lab.join("profile")
            || (path != lab.join("projects.json") && path != lab.join("closed.sqlite3"))
            || custody.starts_with(lab.parent().ok_or("Missing output")?)
            || custody.canonicalize().ok().as_ref() != Some(&custody)
            || [
                "ION_REVIEWED_RESTORE",
                "ION_REVIEWED_PROMPT",
                "ION_REVIEWED_PREVIOUS",
                "ION_ACP_EXECUTABLE",
            ]
            .iter()
            .any(|k| env::var_os(k).is_some())
        {
            return Err("Invalid recovery scope".into());
        }
        migration_scope::validate(&home, &path, &json!([]))?;
        Ok(Self {
            home,
            path,
            custody,
        })
    }
}

fn ask(prompt: &str) -> Result<String, String> {
    print!("{prompt} ");
    io::stdout().flush().map_err(|_| "Terminal unavailable")?;
    let mut line = String::new();
    io::stdin()
        .lock()
        .take(1024)
        .read_line(&mut line)
        .map_err(|_| "Invalid response")?;
    if !line.ends_with('\n') {
        return Err("Incomplete response".into());
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

pub fn run(command: &str) -> Result<(), String> {
    let Lab {
        home,
        path,
        custody,
    } = Lab::from_env()?;
    let lab = home.parent().ok_or("Missing lab")?;
    let source = if path.ends_with("projects.json") {
        Source::Electron(&path)
    } else {
        Source::Sqlite(&path)
    };
    let check = |projects: &serde_json::Value| migration_scope::validate(&home, &path, projects);
    let open = || activation::open_checked(&home, source, check);
    let revision = |profile: &ion_storage::v3::desktop_profile::Profile| {
        profile
            .db
            .query_row("SELECT revision FROM profile", [], |r| r.get::<_, i64>(0))
            .map_err(|_| "Missing revision")
    };
    if command == "--prepare-recovery" {
        custody::prepare(&custody, lab, || {
            let profile = open()?;
            if revision(&profile)? != 0 {
                return Err("Expected pristine profile".into());
            }
            let journal = lab.join("journal");
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&journal)
                .map_err(|_| "Journal setup failed")?;
            deletion::initialize(&profile.db, &journal)
        })?;
        println!("verified");
        return Ok(());
    }
    // open_checked can stage a fresh generation. Only preparation may do that.
    if !home
        .join("active-profile.json")
        .symlink_metadata()
        .is_ok_and(|m| m.is_file())
    {
        return Err("Expected active lab".into());
    }
    if command == "--capture-recovery" {
        let (head, seal) = custody::load(&custody, lab)?;
        if seal.is_some() {
            return Err("Checkpoint already exists".into());
        }
        let profile = open()?;
        if revision(&profile)? <= 0 {
            return Err("Expected desktop writes".into());
        }
        check(&desktop_read::load(&profile.db)?)?;
        let proof = recovery::capture(
            &profile,
            source,
            &head,
            SystemTime::now() + Duration::from_secs(3600),
        )?;
        custody::checkpoint(&custody, lab, &head, &proof)?;
        println!("verified");
        return Ok(());
    }
    if command == "--inspect-effects" {
        return inspect(lab, &custody, open);
    }
    Err("Invalid recovery command".into())
}

fn inspect(
    lab: &std::path::Path,
    custody: &std::path::Path,
    open: impl FnOnce() -> Result<ion_storage::v3::desktop_profile::Profile, String>,
) -> Result<(), String> {
    use crate::state::{now, text};
    use ion_storage::v3::recovery::inspection;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Expected active lab and local terminal".into());
    }
    println!(
        "Inspect interrupted work · Quit Ion and stop all workers first. Continuing closes interrupted turns even if you cancel the review. Leave a prompt blank to cancel."
    );
    if ask("Workers stopped? Type stopped to continue.")? != "stopped" {
        return Ok(());
    }
    let (guard, head) = custody::before_checkpoint(custody, lab)?;
    let mut profile = open()?;
    let candidates = inspection::recover_pending(&mut profile, &head, now() as i64)?;
    drop(guard);
    if candidates.is_empty() {
        println!("No pending native dispatches found.");
        return Ok(());
    }
    for (i, c) in candidates.iter().take(20).enumerate() {
        println!(
            "{}  {}  ·  {} jobs  ·  ended {} ms since epoch  ·  {}",
            i + 1,
            text(&c["title"]).escape_default(),
            c["jobs"],
            c["ended"],
            text(&c["id"]).escape_default()
        );
    }
    if candidates.len() > 20 {
        println!("Showing the oldest 20. Run again after review to see more.");
    }
    let selection = ask("Select dispatch by number.")?;
    if selection.is_empty() {
        return Ok(());
    }
    let entry = selection
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| candidates.iter().take(20).nth(i))
        .ok_or("No such dispatch")?;
    let op = text(&entry["id"]);
    println!("Workspace  {}", text(&entry["workspace"]).escape_default());
    let name = ask("Filename in workspace root")?;
    if name.is_empty() {
        return Ok(());
    }
    let observed = match ask("Check mode · Type present or absent.")?.as_str() {
        "present" => inspection::inspect(&profile, &head, op, &name)?,
        "absent" => inspection::inspect_absence(&profile, &head, op, &name)?,
        "" => return Ok(()),
        _ => return Err("Invalid mode".into()),
    };
    println!(
        "Dispatch {} · file \"{}\" · {}",
        op.escape_default(),
        name.escape_default(),
        observed.digest().unwrap_or("absent")
    );
    println!(
        "This records only the current observation. It cannot prove who wrote a file or whether it existed before. The original outcome remains unknown."
    );
    if ask("Retain history? Type retain to confirm, or press Enter to cancel.")? != "retain" {
        println!("Cancelled.");
        return Ok(());
    }
    let (_guard, latest) = custody::before_checkpoint(custody, lab)?;
    if latest.lineage != head.lineage
        || latest.sequence != head.sequence
        || latest.digest != head.digest
    {
        return Err("Changed custody".into());
    }
    inspection::retain_history(&mut profile, &latest, &observed)?;
    println!("History retained. Outcome unknown. No retry was launched.");
    Ok(())
}
