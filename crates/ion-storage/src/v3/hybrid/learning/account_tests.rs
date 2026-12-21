use super::{
    Session,
    tests::{ACP, SCOPE, fixture, project, run},
};
use crate::v3::{
    Result,
    desktop_profile::Profile,
    err,
    hybrid::tests::{Lab, count},
};
use serde_json::{Value, json};

fn reopen(lab: &Lab) -> Result<Session> {
    Session::open(Profile::open(&lab.0.join("profile"))?)
}

fn account(s: &Session, project: &str) -> Result<Value> {
    let mut view = s.dashboard(project, SCOPE, None, 0, 0)?;
    s.account_view(project, SCOPE, &mut view)?;
    Ok(view)
}

fn legacy_witness(lab: &Lab) -> Result<()> {
    let mut s = fixture(lab)?;
    let mut other = project(lab);
    other["id"] = json!("private");
    other["cwd"] = json!(lab.0.join("private"));
    s.profile.edit_projects(&json!([project(lab), other]))?;
    s.configure("p", SCOPE, false, false, false)?;
    s.configure("private", SCOPE, false, false, false)?;
    s.off("private")?;
    s.mark_clean()?;
    // Empty side tables contribute no bytes to the old v5 inventory.
    s.profile
        .db
        .execute_batch(
            "DROP TABLE learning.account_policy; DROP TABLE learning.project_exclusions;",
        )
        .map_err(err)
}

#[test]
fn old_witness_bootstraps_only_explicit_opt_out_and_keeps_it_across_account_cycles() -> Result<()> {
    let lab = Lab::new()?;
    legacy_witness(&lab)?;
    let mut s = reopen(&lab)?;
    assert_eq!(account(&s, "p")?["excluded"], false);
    assert_eq!(account(&s, "private")?["excluded"], true);
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM learning.account_policy"
        )?,
        0
    );
    for automatic in [false, true] {
        s.set_account(SCOPE, false, automatic, true, false)?;
        let mode = if automatic { "auto" } else { "saved" };
        assert_eq!(s.dashboard("p", SCOPE, None, 0, 0)?["mode"], mode);
        assert_eq!(s.dashboard("private", SCOPE, None, 0, 0)?["mode"], "off");
        assert_eq!(account(&s, "private")?["excluded"], true);
        s.account_off()?;
        s.close()?;
        s = reopen(&lab)?;
        assert_eq!(account(&s, "p")?["excluded"], false);
    }
    s.exclude("private", SCOPE, false)?;
    s.close()?;
    let mut s = reopen(&lab)?;
    assert_eq!(account(&s, "private")?["excluded"], false);
    s.set_account(SCOPE, true, false, false, false)?;
    assert_eq!(s.dashboard("private", SCOPE, None, 0, 0)?["mode"], "auto");
    s.close()
}

#[test]
fn unclean_account_restart_requires_explicit_resume_even_after_a_clean_close() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.set_account(SCOPE, false, true, true, false)?;
    drop(s);
    let mut s = reopen(&lab)?;
    assert_eq!(account(&s, "p")?["paused"], true);
    run(&mut s, "interrupted", ACP, &[])?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    s.close()?;
    let mut s = reopen(&lab)?;
    assert_eq!(account(&s, "p")?["paused"], true);
    s.set_account(SCOPE, false, true, true, false)?;
    s.close()?;
    let mut s = reopen(&lab)?;
    assert_eq!(account(&s, "p")?["paused"], false);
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
fn uncheckpointed_account_or_exclusion_changes_block_reopen() -> Result<()> {
    for sql in [
        "UPDATE learning.account_policy SET share_project=1",
        "DELETE FROM learning.project_exclusions",
    ] {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.set_account(SCOPE, true, false, false, false)?;
        s.exclude("p", SCOPE, true)?;
        s.mark_clean()?;
        assert_eq!(s.profile.db.execute(sql, []).map_err(err)?, 1);
        drop(s);
        assert!(reopen(&lab).is_err());
    }
    Ok(())
}

#[test]
fn failed_exclusion_stays_blocked_through_a_settings_save() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.set_account(SCOPE, true, false, false, false)?;
    s.profile
        .db
        .pragma_update(None, "query_only", true)
        .map_err(err)?;
    assert!(s.exclude("p", SCOPE, true).is_err());
    assert_eq!(account(&s, "p")?["paused"], true);
    s.profile
        .db
        .pragma_update(None, "query_only", false)
        .map_err(err)?;
    s.set_account(SCOPE, false, true, true, false)?;
    assert_eq!(s.dashboard("p", SCOPE, None, 0, 0)?["mode"], "off");
    s.close()?;
    assert_eq!(account(&reopen(&lab)?, "p")?["excluded"], true);
    Ok(())
}
