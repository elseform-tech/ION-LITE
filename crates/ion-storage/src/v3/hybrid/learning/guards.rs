use super::{
    Session,
    tests::{ACP, NPM, SCOPE, fixture, run},
};
use crate::v3::{
    Result,
    desktop_profile::Profile,
    err,
    hybrid::{
        DIR,
        tests::{Lab, count},
    },
};
use std::fs;

fn reopen(lab: &Lab) -> Result<Session> {
    Session::open(Profile::open(&lab.0.join("profile"))?)
}

#[test]
fn failed_off_before_first_admission_stays_paused_after_clean_close() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER deny_off BEFORE UPDATE ON main.memory_settings
         WHEN NEW.mode='off' BEGIN SELECT RAISE(ABORT,'denied Off'); END;",
        )
        .map_err(err)?;
    assert!(s.off("p").is_err());
    s.close()?;

    let mut s = reopen(&lab)?;
    run(&mut s, "paused", ACP, &[])?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM turns WHERE turn_id='paused' AND outcome='done'"
        )?,
        1
    );
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "resumed", ACP, &[])?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='resumed'"
        )?,
        1
    );
    s.close()
}

#[test]
fn competing_decisions_withhold_the_original_after_reopen() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "first", NPM, &[])?;
    run(&mut s, "second", "Use pnpm for this project.", &[])?;
    s.close()?;
    let s = reopen(&lab)?;
    let db = &s.profile.db;
    assert_eq!(count(db, "SELECT count(*) FROM memory_entries")?, 1);
    assert_eq!(count(db,"SELECT count(*) FROM memory_entries JOIN memory_sources USING(entry_id)
        WHERE state='disputed' AND fact_key='package.manager' AND content='Use npm for this project.'
        AND turn_id='first'")?,1);
    assert_eq!(count(db, "SELECT count(*) FROM memory_sources")?, 1);
    s.close()
}

#[test]
fn idle_session_preserves_unconfigured_project() -> Result<()> {
    let lab = Lab::new()?;
    fixture(&lab)?.close()?;
    for _ in 0..2 {
        let s = reopen(&lab)?;
        assert_eq!(
            count(&s.profile.db, "SELECT count(*) FROM memory_settings")?,
            0
        );
        assert_eq!(count(&s.profile.db, "SELECT count(*) FROM turns")?, 0);
        s.close()?;
    }
    Ok(())
}

fn idle_witness(lab: &Lab) -> Result<std::path::PathBuf> {
    let s = fixture(lab)?;
    let witness = super::super::path(&s.profile.db)?
        .parent()
        .unwrap()
        .join(DIR)
        .join("learning.sqlite3");
    s.close()?;
    Ok(witness)
}

#[test]
fn stale_or_missing_learning_witness_blocks_reopen() -> Result<()> {
    for missing in [false, true] {
        let lab = Lab::new()?;
        let witness = idle_witness(&lab)?;
        let old = fs::read(&witness).map_err(err)?;
        let mut s = reopen(&lab)?;
        s.configure("p", SCOPE, false, true, true)?;
        run(&mut s, "advance", NPM, &[])?;
        s.close()?;
        reopen(&lab)?.close()?;
        if missing {
            fs::remove_file(&witness).map_err(err)?;
        } else {
            fs::write(&witness, old).map_err(err)?;
        }
        assert!(reopen(&lab).is_err());
        assert_eq!(witness.exists(), !missing);
    }
    Ok(())
}
