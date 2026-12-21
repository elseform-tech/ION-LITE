//! Local settings and one bounded audience. Never project account fingerprints,
//! source IDs, evidence, prompts or credential material into renderer metadata.
use super::*;

const PAGE: usize = 20;
const LIMIT: usize = 200;

impl Session {
    pub fn dashboard(
        &self,
        project: &str,
        scope: &str,
        department: Option<&str>,
        offset: usize,
        now: i64,
    ) -> Result<Value> {
        self.dashboard_filtered(project, scope, department, offset, now, &Value::Null)
    }

    pub fn dashboard_filtered(
        &self,
        project: &str,
        scope: &str,
        department: Option<&str>,
        offset: usize,
        now: i64,
        filters: &Value,
    ) -> Result<Value> {
        if offset > LIMIT || now < 0 {
            return Err("Invalid memory page".into());
        }
        let mut view = self.settings(project, scope, department)?;
        let search = filters["search"].as_str().unwrap_or("").trim();
        if search.len() > 512 {
            return Err("Memory search is too long".into());
        }
        let pinned = filters["pinned"] == true;
        let mut stmt=self.profile.db.prepare_cached(
            "SELECT entry_id,content,revision,origin,state,pinned,updated_at,fact_key,category,authority
             FROM memory_entries WHERE project_id=? AND department_id IS ?
             AND (expires_at IS NULL OR expires_at>?) ORDER BY pinned DESC,updated_at DESC,entry_id LIMIT 200"
        ).map_err(err)?;
        let mut rows = stmt.query(params![project, department, now]).map_err(err)?;
        let (entries, total, matched) = page(
            &mut rows,
            department,
            offset,
            &search.to_lowercase(),
            pinned,
        )
        .map_err(err)?;
        view["entries"] = Value::Array(entries);
        view["department"] = json!(department);
        view["offset"] = json!(offset);
        view["nextOffset"] = json!((offset + PAGE < matched).then_some(offset + PAGE));
        view["total"] = json!(total);
        view["matched"] = json!(matched);
        view["limit"] = json!(LIMIT);
        Ok(view)
    }

    pub(super) fn settings(
        &self,
        project: &str,
        scope: &str,
        department: Option<&str>,
    ) -> Result<Value> {
        let verified = scope.len() == 64 && scope.bytes().all(|b| b.is_ascii_hexdigit());
        let (mode,files,feedback,share,revision,content,changed,open):(String,bool,bool,bool,i64,i64,bool,bool)=
        self.profile.db.query_row("SELECT coalesce(mode,'off'),coalesce(learn_files,0),coalesce(learn_feedback,0),
            coalesce(share_project,0),coalesce(policy_revision,0),coalesce(content_revision,0),
            coalesce(scope_key<>?2,0),coalesce(use_open,0)
            FROM projects p LEFT JOIN memory_settings USING(project_id) WHERE p.project_id=?1
            AND (?3 IS NULL OR EXISTS(SELECT 1 FROM departments WHERE project_id=?1 AND department_id=?3))",
            params![project,scope,department],|row|row.try_into()).map_err(err)?;
        let paused = mode != "off"
            && (!verified
                || changed
                || !open
                || self.blocked.contains(project)
                || !self.armed.contains(project));
        let undo = self
            .undo_revision(project)
            .filter(|_| mode == "auto" && !paused);
        Ok(
            json!({"mode":mode,"files":files,"feedback":feedback,"share":share,"verified":verified,
            "accountChanged":verified && changed,"paused":paused,"policyRevision":revision,
            "contentRevision":content,"undoRevision":undo}),
        )
    }
}

fn page(
    rows: &mut rusqlite::Rows<'_>,
    department: Option<&str>,
    offset: usize,
    search: &str,
    pinned: bool,
) -> rusqlite::Result<(Vec<Value>, usize, usize)> {
    let mut entries = vec![];
    let (mut total, mut matched) = (0, 0);
    while let Some(row) = rows.next()? {
        total += 1;
        let body: String = row.get(1)?;
        if pinned && !row.get::<_, bool>(5)? {
            continue;
        }
        if !search.is_empty() && !body.to_lowercase().contains(search) {
            continue;
        }
        if matched >= offset && entries.len() < PAGE {
            entries.push(entry(row, department, body)?);
        }
        matched += 1;
    }
    Ok((entries, total, matched))
}

fn entry(
    row: &rusqlite::Row<'_>,
    department: Option<&str>,
    body: String,
) -> rusqlite::Result<Value> {
    let state = row.get::<_, String>(4)?;
    Ok(
        json!({"id":row.get::<_,String>(0)?,"text":body,"department":department,
        "revision":row.get::<_,i64>(2)?,"origin":row.get::<_,String>(3)?,
        "state":state,"disputed":state=="disputed","pinned":row.get::<_,bool>(5)?,
        "updatedAt":row.get::<_,i64>(6)?,"key":row.get::<_,String>(7)?,
        "category":row.get::<_,String>(8)?,"authority":row.get::<_,String>(9)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{NPM, SCOPE, fixture, project, run};
    use super::*;
    use crate::v3::hybrid::tests::Lab;

    fn reopen(lab: &Lab) -> Result<Session> {
        Session::open(Profile::open(&lab.0.join("profile"))?)
    }

    #[test]
    fn one_audience_per_page_with_filtered_counts() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        assert_eq!(s.dashboard("p", "", None, 0, 1)?["mode"], "off");
        s.configure("p", SCOPE, false, false, true)?;
        s.add_note("p", SCOPE, None, "Shared", false, 2)?;
        for i in 0..21 {
            s.add_note("p", SCOPE, Some("d"), &format!("Local {i}"), i == 0, 3 + i)?;
        }
        let page = s.dashboard("p", SCOPE, Some("d"), 0, 40)?;
        assert_eq!(page["total"], 21);
        assert_eq!(page["entries"].as_array().unwrap().len(), PAGE);
        assert_eq!(page["nextOffset"], 20);
        assert_eq!(page["entries"][0]["text"], "Local 0");
        assert!(!page.to_string().contains("Shared"));
        let last = s.dashboard("p", SCOPE, Some("d"), 20, 40)?;
        assert_eq!(last["entries"][0]["text"], "Local 1");
        assert!(last["nextOffset"].is_null());
        let search = s.dashboard_filtered(
            "p",
            SCOPE,
            Some("d"),
            0,
            40,
            &json!({"search":"LOCAL","pinned":true}),
        )?;
        assert_eq!(search["matched"], 1);
        assert_eq!(search["total"], 21);
        assert!(s.dashboard("p", SCOPE, Some("removed"), 0, 40).is_err());
        s.close()
    }

    #[test]
    fn account_confirmation_and_interruption_require_explicit_reactivation() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        let other = "b".repeat(64);
        s.configure("p", SCOPE, true, false, false)?;
        let changed = s.dashboard("p", &other, None, 0, 5)?;
        assert_eq!(changed["accountChanged"], true);
        assert_eq!(changed["paused"], true);
        assert!(!changed.to_string().contains(SCOPE));
        let rev = changed["policyRevision"].as_i64().unwrap();
        assert!(
            s.confirm_account("p", &other, rev - 1, false, true, false)
                .is_err()
        );
        s.confirm_account("p", &other, rev, false, true, false)?;
        assert_eq!(s.dashboard("p", &other, None, 0, 5)?["paused"], false);
        drop(s);
        let mut s = reopen(&lab)?;
        assert_eq!(s.dashboard("p", &other, None, 0, 6)?["paused"], true);
        s.configure("p", &other, false, false, false)?;
        s.mark_clean()?;
        drop(s);
        let s = reopen(&lab)?;
        assert_eq!(s.dashboard("p", &other, None, 0, 7)?["paused"], false);
        s.close()
    }

    #[test]
    fn desktop_retry_and_undo_stay_bound_to_one_turn() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, true, true)?;
        let req = json!({"project":"p","prompt":NPM,"clientOperationId":format!("{}:send",s.profile().epoch()?)});
        let task = json!({"id":"t","title":"Test","turns":[{"id":"u","at":10,"resources":{}}]});
        assert_eq!(s.submit(&req, Some(&task), SCOPE)?, None);
        assert_eq!(s.submit(&req, None, SCOPE)?.as_deref(), Some("t"));
        s.start("u", 11, false)?;
        let turn = json!({"id":"u","status":"done","text":"Reply","endedAt":12});
        s.terminal(&turn, 12, SCOPE)?;
        s.retry_terminal("p", "t", &turn, SCOPE)?;
        assert!(s.retry_terminal("p", "other", &turn, SCOPE).is_err());
        let view = s.dashboard("p", SCOPE, None, 0, 13)?;
        assert_eq!(view["entries"][0]["origin"], "user");
        assert_eq!(view["entries"][0]["text"], NPM);
        assert!(view["undoRevision"].is_i64());
        assert!(s.dashboard("p", "", None, 0, 13)?["undoRevision"].is_null());
        s.close()
    }

    #[test]
    fn disputes_resolve_and_off_retains_local_deletion() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, true, true)?;
        run(&mut s, "first", NPM, &[])?;
        run(&mut s, "second", "Use pnpm for this project.", &[])?;
        let page = s.dashboard("p", SCOPE, None, 0, 50)?;
        assert_eq!(page["entries"][0]["state"], "disputed");
        let id = page["entries"][0]["id"].as_str().unwrap();
        s.edit(&s.note("p", id)?, SCOPE, NPM, 51)?;
        s.off("p")?;
        assert_eq!(
            s.dashboard("p", "", None, 0, 52)?["entries"][0]["state"],
            "active"
        );
        s.forget(&s.note("p", id)?)?;
        assert_eq!(s.dashboard("p", "", None, 0, 53)?["total"], 0);
        s.close()
    }

    #[test]
    fn roster_cascade_commits_with_the_witness() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, false, false)?;
        let id = s.add_note("p", SCOPE, Some("d"), "Private", true, 3)?;
        let mut p = project(&lab);
        p["departments"].as_array_mut().unwrap().remove(0);
        p["bots"].as_array_mut().unwrap().remove(0);
        s.profile_mut().edit_projects(&json!([p]))?;
        drop(s);
        let s = reopen(&lab)?;
        assert!(s.note("p", &id).is_err());
        assert_eq!(s.dashboard("p", SCOPE, None, 0, 10)?["contentRevision"], 2);
        s.close()
    }
}
