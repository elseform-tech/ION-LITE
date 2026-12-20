use crate::state::{Desktop, id, list};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn chat(key: &str, pinned: bool, archived: bool) -> Value {
    json!({"id":key,"title":key,"pinned":pinned,"archived":archived,
        "turns":[{"id":format!("turn-{key}"),"prompt":key,"access":"approval","status":"done",
            "text":format!("Saved {key}"),"jobs":[]}]})
}

#[test]
fn edits_preserve_unloaded_pinned_unpinned_and_archived_chats() {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-pages-{}", id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let lab = Lab(root);
    let home = lab.0.join("profile");
    let source = lab.0.join("projects.json");
    for dir in [&home, &lab.0.join("P"), &lab.0.join("Q")] {
        fs::create_dir(dir).unwrap();
    }
    let mut tasks: Vec<_> = (1..=52)
        .map(|i| chat(&format!("pin{i}"), true, false))
        .collect();
    tasks.extend([chat("a", false, false), chat("b", false, false)]);
    tasks.extend((1..=51).map(|i| chat(&format!("old{i}"), false, true)));
    let bots = json!([{"id":"qa","name":"QA","role":"Check","kind":"qa","reviewer":true}]);
    let input = json!([
        {"id":"p","name":"P","cwd":lab.0.join("P"),"bots":bots,"departments":[],"tasks":tasks},
        {"id":"q","name":"Q","cwd":lab.0.join("Q"),"bots":bots,"departments":[],"tasks":[chat("foreign",false,false)]}
    ]);
    fs::write(&source, input.to_string()).unwrap();
    let open = || Desktop::migrated(&home, json!({}), &source).unwrap();
    let mut d = open();
    let p = d.project("p").unwrap();
    let loaded = list(&p["tasks"]);
    assert_eq!(loaded.len(), 100);
    assert_eq!(p["moreActive"], true);
    assert_eq!(p["moreArchived"], true);
    assert!(loaded.iter().all(|t| t["turns"] == json!([])
        && !["pin51", "pin52", "a", "b", "old51"].contains(&t["id"].as_str().unwrap())));
    d.command(
        "/api/chat",
        &json!({"project":"p","task":"pin1","title":"Edited"}),
    )
    .unwrap();
    d.command("/api/bot",&json!({"project":"p","id":"qa","name":"QA","role":"Verify releases","kind":"qa","reviewer":true})).unwrap();
    drop(d);

    let mut d = open();
    assert_eq!(
        d.project("p").unwrap()["bots"][0]["role"],
        "Verify releases"
    );
    assert_eq!(d.project("q").unwrap()["bots"][0]["role"], "Check");
    let sidebar =
        |after: &str, archived: bool| json!({"project":"p","archived":archived,"after":after});
    let history = |task: &str| json!({"project":"p","task":task});
    assert!(
        d.command("/api/sidebar", &sidebar("foreign", false))
            .is_err()
    );
    assert!(d.command("/api/history", &history("foreign")).is_err());
    assert!(d.command("/api/sidebar", &sidebar("pin50", true)).is_err());
    for (after, archived, expected) in [
        ("pin50", false, vec!["pin51", "pin52", "a", "b"]),
        ("old50", true, vec!["old51"]),
    ] {
        let page = d
            .command("/api/sidebar", &sidebar(after, archived))
            .unwrap();
        assert_eq!(page["more"], false);
        assert_eq!(
            list(&page["tasks"])
                .iter()
                .map(|t| t["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
    }
    assert_eq!(list(&d.project("p").unwrap()["tasks"]).len(), tasks.len());
    for original in tasks {
        let key = original["id"].as_str().unwrap();
        let row = d.command("/api/history", &history(key)).unwrap();
        assert_eq!(row["title"], if key == "pin1" { "Edited" } else { key });
        assert_eq!(row["pinned"], original["pinned"]);
        assert_eq!(row["archived"], original["archived"]);
        assert_eq!(list(&row["turns"]).len(), 1);
        for field in ["id", "prompt", "status", "text"] {
            assert_eq!(
                row["turns"][0][field], original["turns"][0][field],
                "{key} {field}"
            );
        }
    }

    drop(d);
    let mut d = open();
    let found = d
        .command("/api/search", &json!({"project":"p","query":"Saved b"}))
        .unwrap();
    assert_eq!(found["tasks"][0]["id"], "b");
    assert!(found["tasks"][0].get("threads").is_none());
    assert_eq!(
        d.command("/api/history", &history("b")).unwrap()["turns"][0]["text"],
        "Saved b"
    );
    assert!(
        d.command("/api/sidebar", &json!({"project":"p","archived":"false"}))
            .is_err()
    );
    d.command(
        "/api/chat",
        &json!({"project":"p","task":"pin50","pinned":false}),
    )
    .unwrap();
    let page = d.command("/api/sidebar", &sidebar("pin50", false)).unwrap();
    assert_eq!(page["more"], true);
    assert_eq!(list(&page["tasks"]).len(), 1);
    assert_eq!(page["tasks"][0]["id"], "pin51");
    let page = d.command("/api/sidebar", &sidebar("pin51", false)).unwrap();
    assert_eq!(page["more"], false);
    assert_eq!(
        list(&page["tasks"])
            .iter()
            .map(|t| t["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["pin52", "a", "b"]
    );
    assert_eq!(list(&d.project("p").unwrap()["tasks"]).len(), 104);
}
