// Compiled only inside the disposable archived ion-storage crate.
use ion_storage::Store;
use serde_json::json;
use std::{env, fs, path::PathBuf};

fn main() {
    let candidate = PathBuf::from(env::args_os().nth(1).unwrap());
    let lab = candidate.parent().unwrap();
    let scratch = env::current_exe().unwrap();
    let scratch = scratch.parent().unwrap();
    let output = lab.parent().unwrap();
    assert_eq!(lab, output.join("lab"));
    assert_eq!(output.parent(), Some(scratch));
    assert!(
        output
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ion-downgrade-")
    );
    let before = candidate == lab.join("fallback");
    assert!(before || candidate == lab.join("candidate"));
    let database = candidate.join("v2/ion.sqlite3");
    assert_eq!(database.canonicalize().unwrap(), database);
    let bytes = fs::read(&database).unwrap();
    assert_eq!(&bytes[60..64], &2u32.to_be_bytes());
    let halted = json!({"id":"halted","at":3,"prompt":"Stop this read","access":"approval",
        "status":"stopped","text":"Partial response","jobs":[]});
    let prior = json!({"id":"prior","at":2,"prompt":"@QA @Delivery Prior checklist",
        "mentions":[{"id":"qa","name":"QA"}],"departmentMentions":[{"id":"delivery","name":"Delivery"}],
        "resources":{"mode":"balanced","maxAgents":6,"parallel":3},
        "access":"approval","status":"done","text":"Checks complete","jobs":[]});
    let report = json!({"id":"job-qa","botId":"qa","name":"QA","role":"Check","kind":"qa","roleReason":"Requested by you.",
            "prompt":"Check the release list","reviewOnly":true,"readOnly":true,"review":false,"temporary":false,"dependsOn":[],"operationId":"checks","status":"done","text":"Three checks passed"});
    let mut expected = json!([{"id":"p","name":"Northstar","cwd":lab.join("Northstar"),"departments":[],
        "bots":[{"id":"qa","name":"QA","role":"Verify releases","kind":"qa","reviewer":true}],
        "tasks":[{"id":"t","title":"Release","threads":{},"pinned":true,"archived":false,
          "turns":[{"id":"u","at":1,"prompt":"Baseline","mentions":[],"departmentMentions":[],"resources":{"mode":"auto","maxAgents":12,"parallel":6},
          "access":"approval","status":"done","text":"Original reply","jobs":[report]}]},
          {"id":"retired","title":"Prior release","threads":{},"pinned":false,"archived":true,"turns":[prior,halted]}]}]);
    if before {
        expected[0]["bots"][0]["role"] = json!("Check");
        expected[0]["tasks"][0]["title"] = json!("Baseline");
        expected[0]["tasks"][0]["pinned"] = json!(false);
        expected[0]["tasks"][1]["archived"] = json!(false);
        expected[0]["tasks"][1]["pinned"] = json!(true);
    }
    for _ in 0..2 {
        let reader = Store::open(&candidate).unwrap();
        assert!(reader.load().unwrap() == expected);
        assert_eq!(reader.result(r#"["p","u","chief","checks"]"#).unwrap(), Some(json!({"success":true})));
        drop(reader);
        assert!(fs::read(&database).unwrap() == bytes);
    }
    fs::File::create_new(scratch.join(if before { "verified-before" } else { "verified" })).unwrap();
}
