use super::{
    Session,
    tests::{DEPT, NPM, SCOPE, fixture, project, run},
};
use crate::v3::{
    Result,
    desktop_profile::Profile,
    err,
    hybrid::tests::{Lab, count},
};
use serde_json::json;

const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PROMPT: &str = "Design, keep settings labels short from now on.";
const LABELS: &str = "Keep settings labels short from now on.";
const EDIT: &str = "Use sentence case for menu labels.";

fn reopen(s: Session, lab: &Lab) -> Result<Session> {
    s.close()?;
    Session::open(Profile::open(&lab.0.join("profile"))?)
}

fn only_id(s: &Session) -> Result<String> {
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        1
    );
    s.profile
        .db
        .query_row("SELECT entry_id FROM memory_entries", [], |row| row.get(0))
        .map_err(err)
}

fn private(lab: &Lab, share: bool) -> Result<(Session, String)> {
    let mut s = fixture(lab)?;
    s.configure("p", SCOPE, false, true, share)?;
    run(&mut s, "private", PROMPT, DEPT)?;
    let id = only_id(&s)?;
    Ok((s, id))
}

#[test]
fn preview_shows_exact_private_text_and_creates_an_independent_manual_copy() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let note = s.note("p", &id)?;
    let preview = s.preview_share(&note, SCOPE, 20)?;
    assert_eq!(preview.project(), "p");
    assert_eq!(preview.content(), LABELS);
    assert_eq!(preview.content(), note.content());
    assert_eq!(only_id(&s)?, id);
    let copy = s.confirm_share(preview, SCOPE, 21)?;
    assert_ne!(copy, id);
    assert_eq!(s.note("p", &copy)?.content(), LABELS);
    assert_eq!(count(&s.profile.db,"SELECT count(*) FROM memory_entries e WHERE department_id IS NULL
        AND origin='manual' AND NOT EXISTS(SELECT 1 FROM memory_sources s WHERE s.entry_id=e.entry_id)")?,1);
    edit_and_forget_original(s, &lab, &id, &copy)
}

fn edit_and_forget_original(mut s: Session, lab: &Lab, id: &str, copy: &str) -> Result<()> {
    let original = s.note("p", id)?;
    s.edit(&original, SCOPE, EDIT, 22)?;
    let edited = s.note("p", id)?;
    assert_eq!(edited.content(), EDIT);
    assert!(edited.revision() > original.revision());
    assert_eq!(s.note("p", copy)?.content(), LABELS);
    s.forget(&edited)?;
    let s = reopen(s, lab)?;
    assert_eq!(only_id(&s)?, copy);
    assert_eq!(s.note("p", copy)?.content(), LABELS);
    assert!(s.note("p", id).is_err());
    s.close()
}

#[test]
fn sharing_requires_current_policy_and_account_at_both_steps() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, false)?;
    assert!(s.preview_share(&s.note("p", &id)?, SCOPE, 20).is_err());
    s.configure("p", SCOPE, false, true, true)?;
    let source = s.note("p", &id)?;
    assert!(s.preview_share(&source, OTHER, 21).is_err());
    let preview = s.preview_share(&source, SCOPE, 22)?;
    assert!(s.confirm_share(preview, OTHER, 23).is_err());
    let preview = s.preview_share(&source, SCOPE, 24)?;
    s.configure("p", SCOPE, false, true, false)?;
    s.configure("p", SCOPE, false, true, true)?;
    assert!(s.confirm_share(preview, SCOPE, 25).is_err());
    assert_eq!(only_id(&s)?, id);
    s.close()
}

#[test]
fn editing_or_forgetting_the_source_invalidates_pending_share() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let old = s.note("p", &id)?;
    let preview = s.preview_share(&old, SCOPE, 20)?;
    s.edit(&old, SCOPE, EDIT, 21)?;
    assert!(s.confirm_share(preview, SCOPE, 22).is_err());
    assert!(s.forget(&old).is_err());
    let current = s.note("p", &id)?;
    let preview = s.preview_share(&current, SCOPE, 23)?;
    s.forget(&current)?;
    assert!(s.confirm_share(preview, SCOPE, 24).is_err());
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    s.close()
}

#[test]
fn equal_project_and_department_labels_never_share_note_access() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    let mut second = project(&lab);
    second["id"] = json!("second");
    second["cwd"] = json!(lab.0.join("second"));
    s.profile.edit_projects(&json!([project(&lab), second]))?;
    for p in ["p", "second"] {
        s.configure(p, SCOPE, false, true, true)?;
    }
    run(&mut s, "private", PROMPT, DEPT)?;
    let id = only_id(&s)?;
    assert!(s.note("second", &id).is_err());
    let source = s.note("p", &id)?;
    let preview = s.preview_share(&source, SCOPE, 20)?;
    let copy = s.confirm_share(preview, SCOPE, 21)?;
    assert!(s.note("second", &copy).is_err());
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE project_id='second'"
        )?,
        0
    );
    s.close()
}

#[test]
fn pin_keeps_proof_and_unpin_restores_the_original_deadline() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let original = s.note("p", &id)?;
    assert_eq!(original.id(), id);
    let expiry = count(&s.profile.db, "SELECT expires_at FROM memory_entries")?;
    s.pin(&original, SCOPE, true, 100)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT pinned=1 AND expires_at IS NULL AND origin='user' FROM memory_entries"
        )?,
        1
    );
    let mut s = reopen(s, &lab)?;
    let pinned = s.note("p", &id)?;
    assert!(pinned.revision() > original.revision());
    s.pin(&pinned, SCOPE, false, 200)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT expires_at FROM memory_entries WHERE pinned=0"
        )?,
        expiry
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='private'"
        )?,
        1
    );
    s.close()
}

#[test]
fn manual_edit_removes_automatic_provenance_and_expiry() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let note = s.note("p", &id)?;
    assert!(s.edit(&note, OTHER, EDIT, 19).is_err());
    s.edit(&note, SCOPE, EDIT, 20)?;
    assert!(s.pin(&note, SCOPE, true, 21).is_err());
    let mut s = reopen(s, &lab)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT origin='manual' AND expires_at IS NULL FROM memory_entries"
        )?,
        1
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        0
    );
    run(&mut s, "refresh", PROMPT, DEPT)?;
    assert_eq!(s.note("p", &id)?.content(), EDIT);
    s.close()
}

#[test]
fn forgetting_two_values_while_off_prevents_a_b_a_replay() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    let pnpm = "Use pnpm for this project.";
    for (id, prompt) in [("a", NPM), ("b", pnpm)] {
        s.configure("p", SCOPE, false, true, true)?;
        run(&mut s, id, prompt, &[])?;
        let entry = only_id(&s)?;
        s.off("p")?;
        let note = s.note("p", &entry)?;
        assert_eq!(note.content(), prompt);
        s.forget(&note)?;
    }
    check_suppression(reopen(s, &lab)?, pnpm)
}

fn check_suppression(mut s: Session, pnpm: &str) -> Result<()> {
    s.configure("p", SCOPE, false, true, true)?;
    for (id, prompt) in [("a-again", "USE NPM FOR THIS PROJECT."), ("b-again", pnpm)] {
        run(&mut s, id, prompt, &[])?;
        assert_eq!(
            count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
            0
        );
    }
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(DISTINCT digest) FROM forgotten_facts
        WHERE project_id='p' AND department_id IS NULL AND fact_key='package.manager'"
        )?,
        2
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        0
    );
    s.close()
}

#[test]
fn undo_requires_the_latest_revision_and_cannot_replay() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "initial", NPM, &[])?;
    let old = s.undo_revision("p").unwrap();
    run(
        &mut s,
        "correct",
        "Correction: use pnpm for this project.",
        &[],
    )?;
    let latest = s.undo_revision("p").unwrap();
    assert_ne!(old, latest);
    assert!(s.undo("p", SCOPE, old, 20).is_err());
    s.undo("p", SCOPE, latest, 21)?;
    assert!(s.undo("p", SCOPE, latest, 22).is_err());
    let s = reopen(s, &lab)?;
    assert_eq!(s.note("p", &only_id(&s)?)?.content(), NPM);
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='initial'"
        )?,
        1
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        1
    );
    s.close()
}

#[test]
fn undo_expires_and_cannot_cross_accounts_or_reopen() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let rev = s.undo_revision("p").unwrap();
    assert!(s.undo("p", OTHER, rev, 20).is_err());
    let at = count(
        &s.profile.db,
        "SELECT ended_at FROM turns WHERE turn_id='private'",
    )?;
    assert!(s.undo("p", SCOPE, rev, at + 300_000).is_err());
    assert_eq!(s.note("p", &id)?.content(), LABELS);
    run(&mut s, "another", NPM, &[])?;
    let latest = s.undo_revision("p").unwrap();
    let mut s = reopen(s, &lab)?;
    assert_eq!(s.undo_revision("p"), None);
    assert!(s.undo("p", SCOPE, latest, 30).is_err());
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        2
    );
    s.close()
}

#[test]
fn unchanged_confirmation_has_no_new_undo_and_edit_blocks_old_undo() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let old = s.undo_revision("p").unwrap();
    let note = s.note("p", &id)?;
    s.edit(&note, SCOPE, EDIT, 20)?;
    assert!(s.undo("p", SCOPE, old, 21).is_err());
    assert_eq!(s.note("p", &id)?.content(), EDIT);
    run(&mut s, "new", NPM, &[])?;
    let mut s = reopen(s, &lab)?;
    run(&mut s, "repeat", NPM, &[])?;
    assert_eq!(s.undo_revision("p"), None);
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        2
    );
    s.close()
}

#[test]
fn failed_undo_leaves_note_proof_and_revision_intact() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    let rev = s.undo_revision("p").unwrap();
    let before = count(&s.profile.db, "SELECT revision FROM profile")?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER deny_undo AFTER DELETE ON main.memory_entries
        BEGIN SELECT RAISE(ABORT,'denied Undo'); END;",
        )
        .map_err(err)?;
    let error = s.undo("p", SCOPE, rev, 20).unwrap_err();
    assert!(error.contains("denied Undo"), "{error}");
    assert_eq!(
        count(&s.profile.db, "SELECT revision FROM profile")?,
        before
    );
    s.profile
        .db
        .execute_batch("DROP TRIGGER deny_undo")
        .map_err(err)?;
    let s = reopen(s, &lab)?;
    assert_eq!(s.note("p", &id)?.content(), LABELS);
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='private'"
        )?,
        1
    );
    s.close()
}

#[test]
fn undo_before_deadline_removes_only_the_new_batch() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    run(
        &mut s,
        "batch",
        &format!("{NPM} Use ACP for all ION-Lite runtimes."),
        &[],
    )?;
    let rev = s.undo_revision("p").unwrap();
    let at = count(
        &s.profile.db,
        "SELECT ended_at FROM turns WHERE turn_id='batch'",
    )?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        3
    );
    s.undo("p", SCOPE, rev, at + 299_999)?;
    assert_eq!(s.undo_revision("p"), None);
    let s = reopen(s, &lab)?;
    assert_eq!(only_id(&s)?, id);
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        1
    );
    s.close()
}

use super::{
    Rule,
    tests::{begin, complete},
};
use crate::v3::turns::Outcome;

fn manager(
    department: Option<&'static str>,
    authority: &'static str,
    content: &'static str,
) -> Rule<'static> {
    Rule {
        department,
        key: "package.manager",
        authority,
        content,
    }
}

#[test]
fn explicit_authority_and_exact_exception_survive_reopen() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, false, true)?;
    let req = s.save_rule("p", SCOPE, manager(None, "requirement", "Use pnpm."), 20)?;
    s.save_rule("p", SCOPE, manager(Some("d"), "default", "Use Yarn."), 21)?;
    let exception = Rule {
        key: "package.manager.legacy-importer",
        ..manager(Some("d"), "exception", "Use npm.")
    };
    let exact = s.save_rule("p", SCOPE, exception, 22)?;
    let mut s = reopen(s, &lab)?;
    let select =
        |dept, component| s.effective_rule("p", SCOPE, dept, "package.manager", component, 23);
    assert_eq!(select(Some("d"), Some("legacy-importer"))?, Some(exact));
    for (dept, component) in [
        (Some("d"), None),
        (Some("q"), Some("legacy-importer")),
        (None, None),
    ] {
        assert_eq!(select(dept, component)?.as_ref(), Some(&req));
    }
    assert!(
        s.save_rule("p", SCOPE, manager(None, "default", "Use Bun."), 24)
            .is_err()
    );
    assert!(
        s.save_rule("p", SCOPE, manager(Some("q"), "exception", "Use Bun."), 25)
            .is_err()
    );
    assert!(
        s.effective_rule("p", OTHER, None, "package.manager", None, 26)
            .is_err()
    );
    s.close()
}

#[test]
fn pending_learning_cannot_restore_an_absent_key_after_create_and_forget() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    begin(&mut s, "old", NPM, &[], false)?;
    let id = s.save_rule("p", SCOPE, manager(None, "default", "Use pnpm."), 10)?;
    s.forget(&s.note("p", &id)?)?;
    complete(&mut s, "old", Outcome::Done, SCOPE)?;
    let s = reopen(s, &lab)?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM forgotten_facts")?,
        1
    );
    s.close()
}

#[test]
fn dispute_blocks_fallback_until_explicit_resolution() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "project", NPM, &[])?;
    run(&mut s, "local", "Design, always use Yarn.", DEPT)?;
    let local = s
        .effective_rule("p", SCOPE, Some("d"), "package.manager", None, 20)?
        .unwrap();
    run(&mut s, "other", "Design, always use Bun.", DEPT)?;
    let mut s = reopen(s, &lab)?;
    assert!(
        s.effective_rule("p", SCOPE, Some("d"), "package.manager", None, 21)?
            .is_none()
    );
    let note = s.note("p", &local)?;
    assert!(s.preview_share(&note, SCOPE, 22).is_err());
    s.edit(&note, SCOPE, "Use Bun.", 23)?;
    assert_eq!(
        s.effective_rule("p", SCOPE, Some("d"), "package.manager", None, 24)?,
        Some(local)
    );
    s.close()
}

#[test]
fn confirmed_copy_suppresses_equivalent_project_feedback_after_forget() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "private", "Design, always use npm.", DEPT)?;
    let id = only_id(&s)?;
    let old = s.undo_revision("p").unwrap();
    let preview = s.preview_share(&s.note("p", &id)?, SCOPE, 20)?;
    let copy = s.confirm_share(preview, SCOPE, 21)?;
    assert!(s.undo("p", SCOPE, old, 22).is_err());
    s.forget(&s.note("p", &copy)?)?;
    run(&mut s, "project", NPM, &[])?;
    assert_eq!(only_id(&s)?, id);
    s.save_rule("p", SCOPE, manager(None, "default", "Use NPM."), 30)?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM forgotten_facts")?,
        0
    );
    s.close()
}

#[test]
fn saved_mode_failed_off_stays_paused_after_restart() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    s.configure("p", SCOPE, false, false, true)?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER deny_off BEFORE UPDATE ON main.memory_settings
         WHEN NEW.mode='off' BEGIN SELECT RAISE(ABORT,'denied Off'); END;",
        )
        .map_err(err)?;
    assert!(s.off("p").is_err());
    let mut s = reopen(s, &lab)?;
    let note = s.note("p", &id)?;
    assert!(s.preview_share(&note, SCOPE, 22).is_err());
    assert!(s.pin(&note, SCOPE, true, 23).is_err());
    s.forget(&note)?;
    s.close()
}

#[test]
fn expired_preference_cannot_dispute_a_new_observation() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "old", "Keep replies short for this project.", &[])?;
    let expiry = count(&s.profile.db, "SELECT expires_at FROM memory_entries")?;
    begin(
        &mut s,
        "fresh",
        "Give detailed replies for this project.",
        &[],
        false,
    )?;
    s.finish("fresh", expiry, Outcome::Done, Some("Done"), SCOPE)?;
    assert_eq!(
        s.note("p", &only_id(&s)?)?.content(),
        "Give detailed responses."
    );
    s.undo("p", SCOPE, s.undo_revision("p").unwrap(), expiry + 1)?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    s.close()
}

#[test]
fn failed_forget_is_atomic_and_retry_cancels_pending_correction() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "original", NPM, &[])?;
    let note = s.note("p", &only_id(&s)?)?;
    let rev = s.undo_revision("p").unwrap();
    begin(
        &mut s,
        "correction",
        "Correction: use pnpm for this project.",
        &[],
        false,
    )?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER deny_forget AFTER DELETE ON main.memory_entries
        BEGIN SELECT RAISE(ABORT,'denied Forget'); END;",
        )
        .map_err(err)?;
    assert!(s.forget(&note).unwrap_err().contains("denied Forget"));
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM forgotten_facts")?,
        0
    );
    s.profile
        .db
        .execute_batch("DROP TRIGGER deny_forget")
        .map_err(err)?;
    s.forget(&note)?;
    assert!(s.undo("p", SCOPE, rev, 20).is_err());
    complete(&mut s, "correction", Outcome::Done, SCOPE)?;
    let s = reopen(s, &lab)?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM forgotten_facts")?,
        1
    );
    s.close()
}

#[test]
fn manual_snapshot_respects_capacity_and_never_evicts_a_pin() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, id) = private(&lab, true)?;
    super::tests::edit_fixture(
        &mut s,
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<200)
        INSERT INTO memory_entries SELECT 'id'||i,'p',NULL,'pref.'||i,'decision','default','manual',
        'Pinned',lower(hex(randomblob(32))),1,'active',1,1,NULL FROM n;",
    )?;
    let preview = s.preview_share(&s.note("p", &id)?, SCOPE, 20)?;
    assert!(s.confirm_share(preview, SCOPE, 21).is_err());
    s.edit(&s.note("p", "id1")?, SCOPE, "Edited", 22)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE pinned=1"
        )?,
        200
    );
    assert_eq!(s.note("p", "id1")?.content(), "Edited");
    s.close()
}
