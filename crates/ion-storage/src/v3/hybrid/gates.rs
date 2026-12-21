use super::{
    tests::{Lab, count},
    *,
};
use std::process::Command;

pub(super) fn cut(point: &str) {
    if std::env::var("ION_TEST_V5_CUT").as_deref() == Ok(point) {
        std::process::exit(76);
    }
}

fn open(lab: &Path) -> Result<Profile> {
    activation::open(
        &lab.join("profile"),
        Source::Sqlite(&lab.join("closed.sqlite3")),
    )
}

fn imported(lab: &Lab, v4: bool) -> Result<Profile> {
    fs::create_dir(lab.0.join("profile")).map_err(err)?;
    Connection::open(lab.0.join("closed.sqlite3"))
        .map_err(err)?
        .execute_batch(include_str!("../../../tests/fixtures/v3/v2.sql"))
        .map_err(err)?;
    let mut p = open(&lab.0)?;
    if v4 {
        let scope = "a".repeat(64);
        p.edit_memory("p1", &json!({"mode":"saved"}), 1, &scope)?;
        p.edit_memory(
            "p1",
            &json!({"department":"d1","text":"Local note"}),
            2,
            &scope,
        )?;
    }
    Ok(p)
}

#[test]
fn interrupted_upgrade() -> Result<()> {
    if let Some(home) = std::env::var_os("ION_TEST_V5_HOME") {
        let mut p = open(Path::new(&home))?;
        return upgrade(&mut p, true);
    }
    for v4 in [false, true] {
        for point in ["before", "after"] {
            interrupt(v4, point)?;
        }
    }
    Ok(())
}

fn interrupt(v4: bool, point: &str) -> Result<()> {
    let lab = Lab::new()?;
    let p = imported(&lab, v4)?;
    let dir = path(&p.db)?.parent().unwrap().join(DIR);
    let before = identity(&p.db)?;
    let old = version(&p.db)?;
    drop(p);
    let exit = Command::new(std::env::current_exe().map_err(err)?)
        .args(["--exact", "v3::hybrid::gates::interrupted_upgrade"])
        .env("ION_TEST_V5_CUT", point)
        .env("ION_TEST_V5_HOME", &lab.0)
        .status()
        .map_err(err)?;
    assert_eq!(exit.code(), Some(76));
    assert!(dir.join("pending.json").is_file());
    let mut p = open(&lab.0)?;
    if point == "before" {
        assert_eq!(version(&p.db)?, old);
        assert_eq!(identity(&p.db)?, before);
        assert!(!dir.exists());
    } else {
        assert_eq!(version(&p.db)?, 5);
        assert!(dir.join("committed.json").is_file());
    }
    upgrade(&mut p, true)?;
    drop(p);
    let p = open(&lab.0)?;
    assert_eq!(identity(&p.db)?[2], before[2].as_i64().unwrap() + 1);
    assert_eq!(
        count(&p.db, "SELECT count(*) FROM memory_entries")?,
        i64::from(v4)
    );
    assert_eq!(
        count(&p.db, "SELECT count(*) FROM memory_settings")?,
        i64::from(v4)
    );
    assert_eq!(
        count(&p.db, "SELECT revision FROM guard.revision_guard")?,
        identity(&p.db)?[2].as_i64().unwrap()
    );
    assert!(rollback::activation(&p.db).is_err());
    Ok(())
}

#[test]
fn explicit_format_consent_grants_no_project_access() -> Result<()> {
    let lab = Lab::new()?;
    let mut p = Profile::open(&lab.0)?;
    let dir = lab.0.join("v3/sandbox").join(DIR);
    let previous = source::file_digest(path(&p.db)?)?;
    assert!(upgrade(&mut p, false).is_err());
    assert_eq!(memory::settings(&p.db, "p")?.0, "off");
    assert_eq!(source::file_digest(path(&p.db)?)?, previous);
    assert!(!dir.exists());
    assert!(Profile::open(&lab.0).is_err());
    upgrade(&mut p, true)?;
    assert_eq!(source::file_digest(&dir.join("before.sqlite3"))?, previous);
    assert_eq!(version(&p.db)?, 5);
    assert_eq!(count(&p.db, "SELECT count(*) FROM memory_settings")?, 0);
    assert_eq!(identity(&p.db)?[2], 1);
    assert!(memory::check_schema(&p.db).is_err());
    assert!(memory::settings(&p.db, "p").is_err());
    assert!(p.db.execute_batch("UPDATE profile SET revision=2").is_err());
    drop(p);
    let p = Profile::open(&lab.0)?;
    assert_eq!(count(&p.db, "PRAGMA query_only")?, 1);
    Ok(())
}

#[test]
fn reject_busy_unsafe_or_unrecognized_source() -> Result<()> {
    for sql in [
        "PRAGMA user_version=8",
        "PRAGMA foreign_keys=OFF",
        "PRAGMA synchronous=NORMAL",
        "CREATE TABLE unexpected(id)",
        "UPDATE profile SET generation_id='substitution'",
        "UPDATE profile SET revision=9223372036854775807, first_write_revision=1",
        include_str!("../../../tests/fixtures/v3/graph.sql"),
    ] {
        let lab = Lab::new()?;
        let mut p = Profile::open(&lab.0)?;
        p.db.execute_batch(sql).map_err(err)?;
        let before = source::file_digest(path(&p.db)?)?;
        assert!(upgrade(&mut p, true).is_err(), "{sql}");
        assert_eq!(source::file_digest(path(&p.db)?)?, before);
        assert!(!lab.0.join("v3/sandbox").join(DIR).exists());
    }
    Ok(())
}

#[test]
fn invalid_authority_blocks_migration_or_reopen() -> Result<()> {
    for issue in [
        "stale",
        "newer",
        "backup",
        "missing",
        "schema",
        "receipt",
        "edited",
        "downgrade",
    ] {
        let lab = Lab::new()?;
        let mut p = imported(&lab, true)?;
        let file = path(&p.db)?.to_owned();
        let dir = file.parent().unwrap().join(DIR);
        let witness = lab.0.join("profile/revision.witness");
        let prior = fs::read(&witness).map_err(err)?;
        upgrade(&mut p, true)?;
        drop(p);
        tamper(issue, &file, &dir, &witness, prior);
        let before = source::file_digest(&file)?;
        assert!(open(&lab.0).is_err(), "{issue}");
        assert_eq!(source::file_digest(&file)?, before);
    }
    Ok(())
}

fn tamper(issue: &str, file: &Path, dir: &Path, witness: &Path, prior: Vec<u8>) {
    let change = |sql| {
        Connection::open(file)
            .and_then(|db| db.execute_batch(sql))
            .map_err(err)
    };
    match issue {
        "stale" => fs::write(witness, prior).unwrap(),
        "newer" => change("UPDATE profile SET revision=revision+1").unwrap(),
        "backup" => fs::write(dir.join("before.sqlite3"), b"broken").unwrap(),
        "missing" => fs::remove_file(dir.join("committed.json")).unwrap(),
        "receipt" => fs::write(dir.join("committed.json"), b"{}").unwrap(),
        "schema" => change("DROP INDEX memory_order").unwrap(),
        "edited" => change("UPDATE memory_settings SET share_project=1").unwrap(),
        "downgrade" => {
            fs::copy(dir.join("before.sqlite3"), file).unwrap();
        }
        _ => unreachable!(),
    }
}

#[test]
fn full_database_rolls_back_both_files_and_retries_once() -> Result<()> {
    let lab = Lab::new()?;
    let mut p = imported(&lab, true)?;
    let dir = path(&p.db)?.parent().unwrap().join(DIR);
    let revision = identity(&p.db)?;
    let pages = count(&p.db, "PRAGMA page_count")?;
    p.db.pragma_update(None, "max_page_count", pages)
        .map_err(err)?;
    let error = upgrade(&mut p, true).unwrap_err();
    assert!(error.contains("full"), "{error}");
    assert_eq!(identity(&p.db)?, revision);
    assert_eq!(version(&p.db)?, 4);
    assert!(!dir.exists());
    drop(p);
    let mut p = open(&lab.0)?;
    upgrade(&mut p, true)?;
    assert_eq!(
        count(&p.db, "SELECT revision FROM guard.revision_guard")?,
        3
    );
    Ok(())
}

#[test]
fn changed_import_or_invalid_foreign_keys_block_upgrade() -> Result<()> {
    for case in ["source", "foreign key", "seal"] {
        let lab = Lab::new()?;
        let mut p = imported(&lab, true)?;
        let dir = path(&p.db)?.parent().unwrap().to_owned();
        match case {
            "source" => fs::write(dir.join("source"), b"unexpected").map_err(err)?,
            "foreign key" => {
                p.db.execute_batch(
                    "PRAGMA foreign_keys=OFF;
                UPDATE department_memory SET department_id='unknown'; PRAGMA foreign_keys=ON;",
                )
                .map_err(err)?
            }
            _ => fs::write(lab.0.join("profile/profile.lock"), b"damaged").map_err(err)?,
        }
        let before = source::file_digest(path(&p.db)?)?;
        assert!(upgrade(&mut p, true).is_err());
        assert_eq!(version(&p.db)?, 4);
        assert_eq!(source::file_digest(path(&p.db)?)?, before);
        assert!(!dir.join(DIR).exists());
    }
    Ok(())
}

#[test]
fn competing_writer_prevents_backup_or_changes() -> Result<()> {
    let lab = Lab::new()?;
    let mut p = Profile::open(&lab.0)?;
    p.db.busy_timeout(std::time::Duration::ZERO).map_err(err)?;
    let writer = Connection::open(path(&p.db)?).map_err(err)?;
    writer.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
    assert!(upgrade(&mut p, true).is_err());
    assert!(!lab.0.join("v3/sandbox").join(DIR).exists());
    writer.execute_batch("ROLLBACK").map_err(err)?;
    assert_eq!(version(&p.db)?, 3);
    upgrade(&mut p, true)
}

#[test]
fn legacy_import_with_witness_but_no_file_seals_stays_v3() -> Result<()> {
    let lab = Lab::new()?;
    let mut p = imported(&lab, false)?;
    let root = lab.0.join("profile");
    let marker = root.join("active-profile.json");
    let mut legacy = activation::read(&marker)?;
    legacy.as_object_mut().unwrap().remove("file_seals");
    fs::write(&marker, legacy.to_string()).map_err(err)?;
    fs::write(
        root.join("profile.lock"),
        format!("{}!", source::file_digest(&marker)?),
    )
    .map_err(err)?;
    p.db.execute("UPDATE guard.revision_guard SET seal=?", [hash(&legacy)])
        .map_err(err)?;
    activation::verify_witness(&p.db, &root, &legacy)?;
    assert!(upgrade(&mut p, true).unwrap_err().contains("sealed import"));
    assert_eq!(version(&p.db)?, 3);
    drop(p);
    assert_eq!(version(&open(&lab.0)?.db)?, 3);
    Ok(())
}

#[test]
fn interrupted_learning_setup_preserves_sealed_upgrade() -> Result<()> {
    use super::learning::Session;
    if let Some(home) = std::env::var_os("ION_TEST_LEARNING_HOME") {
        return Session::open(open(Path::new(&home))?)?.close();
    }
    for point in ["head-creating", "head-ready"] {
        let lab = Lab::new()?;
        let mut p = imported(&lab, true)?;
        upgrade(&mut p, true)?;
        let before = identity(&p.db)?;
        drop(p);
        interrupt_setup(&lab, point)?;
        let p = open(&lab.0)?;
        assert_eq!(identity(&p.db)?, before);
        verify_saved_reopen(p, &lab, before[2].as_i64().unwrap())?;
    }
    Ok(())
}

fn verify_saved_reopen(p: Profile, lab: &Lab, revision: i64) -> Result<()> {
    use super::learning::Session;
    // Arming the migrated Saved project, configuring Automatic and closing
    // each advance both witnesses exactly once.
    let (key,id):(String,String)=p.db.query_row(
            "SELECT fact_key,entry_id FROM memory_entries WHERE project_id='p1' AND department_id='d1'", [],
            |r|r.try_into()).map_err(err)?;
    let mut s = Session::open(p)?;
    let armed = s.effective_rule("p1", &"a".repeat(64), Some("d1"), &key, None, 10)?;
    assert_eq!(armed, Some(id));
    s.configure("p1", &"a".repeat(64), false, true, false)?;
    s.close()?;
    let p = open(&lab.0)?;
    assert_eq!(count(&p.db, "SELECT count(*) FROM memory_entries")?, 1);
    assert_eq!(
        count(
            &p.db,
            "SELECT policy_revision FROM memory_settings WHERE project_id='p1' AND mode='auto' AND use_open=0"
        )?,
        revision + 2
    );
    assert_eq!(
        count(&p.db, "SELECT revision FROM guard.revision_guard")?,
        revision + 3
    );
    Ok(())
}

fn interrupt_setup(lab: &Lab, point: &str) -> Result<()> {
    let exit = Command::new(std::env::current_exe().map_err(err)?)
        .args([
            "--exact",
            "v3::hybrid::gates::interrupted_learning_setup_preserves_sealed_upgrade",
        ])
        .env("ION_TEST_V5_CUT", point)
        .env("ION_TEST_LEARNING_HOME", &lab.0)
        .status()
        .map_err(err)?;
    assert_eq!(exit.code(), Some(76));
    Ok(())
}
