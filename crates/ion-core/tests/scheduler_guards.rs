use ion_core::scheduler::plan;
use serde_json::{Value, json};

fn project() -> Value {
    json!({"bots":[
        {"id":"a","name":"Ada","role":"Author","departmentId":"docs"},
        {"id":"b","name":"Ben","role":"Researcher"},
        {"id":"qa","name":"QA","role":"Tester","reviewer":true}
    ],"departments":[{"id":"docs","name":"Documentation"}]})
}
fn batch(assignments: Value) -> Value {
    json!({"operationId":"release","assignments":assignments})
}
fn specialist(key: &str, name: &str) -> Value {
    json!({"botId":key,"name":name,"role":"Audit","roleReason":"Independent expertise","prompt":"Check","readOnly":true})
}
fn schedule(turn: &Value, args: &Value) -> Result<Vec<Value>, String> {
    plan(&project(), turn, args, &json!([]))
}

#[test]
fn temporary_identity_bounds_and_collisions() {
    let valid = format!("temp:{}", "a".repeat(40));
    let check =
        |key: &str, name: &str| schedule(&json!({}), &batch(json!([specialist(key, name)])));
    for key in ["temp:a", "temp:A-b_1", &valid] {
        let jobs = check(key, "Reviewer").unwrap();
        assert_eq!(jobs[0]["botId"], key);
        assert_eq!(jobs[0]["temporary"], true);
    }
    for key in [
        "outsider",
        "temp:",
        "temp:_bot",
        "temp:a/b",
        "temp:Review",
        &format!("{valid}x"),
    ] {
        assert!(check(key, "Reviewer").is_err(), "{key}");
    }
    for name in [
        "ChIeF",
        "Independent reviewer",
        "A\nB",
        "aDa",
        "documentation",
    ] {
        assert!(check("temp:new", name).is_err(), "{name}");
    }
    let mut args = batch(json!([
        specialist("temp:x", "X"),
        specialist("temp:y", "Y")
    ]));
    args["temporaryDepartment"] =
        json!({"id":"temp:team","name":"Audit","description":"Review copy"});
    for item in args["assignments"].as_array_mut().unwrap() {
        item["departmentId"] = json!("temp:team")
    }
    let jobs = schedule(&json!({}), &args).unwrap();
    assert_eq!(jobs[0]["department"]["id"], "temp:team");
    assert_eq!(jobs[1]["department"]["temporary"], true);
    let mut collision = args.clone();
    collision["assignments"][0]["botId"] = json!("temp:team");
    assert!(schedule(&json!({}), &collision).is_err());
    args["assignments"].as_array_mut().unwrap().pop();
    assert!(schedule(&json!({}), &args).is_err());
}

#[test]
fn explicit_roles_and_department_membership_are_immutable() {
    let valid = json!({"botId":"a","name":"Ada","role":"Author","departmentId":"docs","prompt":"Read","readOnly":true,"reviewOnly":true});
    let jobs = schedule(&json!({"mentions":[{"id":"a"}]}), &batch(json!([valid]))).unwrap();
    assert_eq!(jobs[0]["roleReason"], "Requested by you.");
    assert_eq!(jobs[0]["department"]["name"], "Documentation");
    for (field, value) in [
        ("role", json!("Tester")),
        ("name", json!("Ben")),
        ("departmentId", json!("other")),
        ("readOnly", json!(false)),
        ("botId", json!(" a ")),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        assert!(
            schedule(&json!({}), &batch(json!([bad]))).is_err(),
            "{field}"
        );
    }
    for group in ["docs", "temp:undeclared"] {
        let mut temp = specialist("temp:copy", "Copy");
        temp["departmentId"] = json!(group);
        assert!(schedule(&json!({}), &batch(json!([temp]))).is_err());
    }
    let prior = json!({"jobs":[{"botId":"temp:x","temporary":true,"name":"X","role":"Audit","department":{"temporary":true,"id":"temp:team","name":"Audit"}}]});
    let mut copy = specialist("temp:copy", "Copy");
    copy["departmentId"] = json!("temp:team");
    let jobs = schedule(&prior, &batch(json!([copy]))).unwrap();
    assert_eq!(jobs[0]["department"]["name"], "Audit");
}

#[test]
fn routing_uses_catalog_defaults_and_only_overrides_incompatible_proposals_for_pins() {
    let mut p = project();
    let models = json!([{"id":"small","efforts":["low"]},{"id":"large","isDefault":true,"efforts":["low","high"],"defaultEffort":"high"}]);
    let mut args = batch(json!([{"botId":"a","prompt":"Write"}]));
    let auto = plan(&p, &json!({}), &args, &models).unwrap();
    assert_eq!(auto[0]["model"], "large");
    assert_eq!(auto[0]["effort"], "high");
    args["assignments"][0]["model"] = json!("small");
    args["assignments"][0]["effort"] = json!("high");
    assert!(plan(&p, &json!({}), &args, &models).is_err());
    assert!(plan(&p, &json!({}), &args, &json!([])).is_err());
    p["departments"][0]["model"] = json!("small");
    let fixed = plan(&p, &json!({}), &args, &models).unwrap();
    assert_eq!(fixed[0]["model"], "small");
    assert_eq!(fixed[0]["modelPinned"], true);
    assert_eq!(fixed[0]["effort"], "low");
    p["bots"][0]["model"] = json!("large");
    args["assignments"][0]["effort"] = json!("low");
    let compatible = plan(&p, &json!({}), &args, &models).unwrap();
    assert_eq!(compatible[0]["model"], "large");
    assert_eq!(compatible[0]["effort"], "low");
}

#[test]
fn operation_and_job_budgets_include_review_and_consultation() {
    let mut args = batch(json!([{"botId":"a","prompt":"Read","readOnly":true}]));
    for op in [" release", "a\nb"] {
        args["operationId"] = json!(op);
        assert!(schedule(&json!({}), &args).is_err());
    }
    args["operationId"] = json!("release");
    args["review"] = json!({"botId":"qa","prompt":"Check"});
    let mut turn = json!({"dispatchCalls":5,"resources":{"maxAgents":2},
        "jobs":vec![json!({"botId":"a","status":"done"});9],
        "exchanges":[{"kind":"peer"},{"kind":"finding"}]});
    assert_eq!(schedule(&turn, &args).unwrap().len(), 2);
    turn["exchanges"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"peer"}));
    assert!(schedule(&turn, &args).is_err());
    turn["exchanges"] = json!([]);
    turn["resources"]["maxAgents"] = json!(1);
    assert!(schedule(&turn, &args).is_err());
    assert!(schedule(&json!({}), &batch(json!([]))).is_err());
}

#[test]
fn reviewer_must_be_permanent_configured_and_independent() {
    let mut args = batch(json!([{"botId":"a","prompt":"Read","readOnly":true}]));
    args["review"] = json!({"botId":"b","prompt":"Check"});
    assert!(schedule(&json!({}), &args).is_err());
    let mut p = project();
    p["bots"][2]["reviewer"] = json!(false);
    assert!(plan(&p, &json!({}), &args, &json!([])).is_ok());
    args["review"]["botId"] = json!("temp:check");
    let temp = json!({"jobs":[{"botId":"temp:check","temporary":true,"readOnly":true,"name":"Analyst","role":"Research"}]});
    assert!(plan(&p, &temp, &args, &json!([])).is_err());
    args["review"]["botId"] = json!("qa");
    for prior in [
        json!({"botId":"qa","status":"skipped"}),
        json!({"botId":"qa","status":"done","readOnly":true}),
        json!({"botId":"qa","status":"done","reviewOnly":true}),
        json!({"botId":"qa","status":"done","review":true}),
        json!({"botId":"b","status":"done"}),
    ] {
        let jobs = schedule(&json!({"jobs":[prior]}), &args).unwrap();
        assert_eq!(jobs[1]["review"], true);
        assert_eq!(jobs[1]["dependsOn"], json!(["a"]));
    }
    assert!(schedule(&json!({"jobs":[{"botId":"qa","status":"done"}]}), &args).is_err());
}

#[test]
fn writes_require_successful_prerequisites_and_mentioned_participants() {
    let write = batch(json!([{"botId":"b","prompt":"Edit"}]));
    for prior in [
        json!({"botId":"a","status":"working"}),
        json!({"botId":"a","status":"done","integration":"recovery"}),
        json!({"botId":"a","status":"failed"}),
        json!({"botId":"a","status":"skipped"}),
    ] {
        assert!(
            schedule(&json!({"jobs":[prior]}), &write).is_err(),
            "{prior}"
        );
    }
    for prior in [
        json!({"botId":"a","status":"failed","resolvedBy":"fix"}),
        json!({"botId":"qa","status":"failed","review":true}),
    ] {
        assert!(
            schedule(&json!({"jobs":[prior]}), &write).is_ok(),
            "{prior}"
        );
    }
    for mut turn in [
        json!({"mentions":[{"id":"a"}]}),
        json!({"departmentMentions":[{"id":"docs"}]}),
    ] {
        assert!(schedule(&turn, &write).is_err());
        turn["jobs"] = json!([{"botId":"a","department":{"id":"docs"},"status":"done"}]);
        assert!(schedule(&turn, &write).is_ok());
    }
    let mut both = batch(
        json!([{"botId":"a","readOnly":true,"prompt":"Inspect"},{"botId":"b","prompt":"Edit","dependsOn":["a"]}]),
    );
    assert_eq!(
        schedule(&json!({}), &both).unwrap()[1]["dependsOn"],
        json!(["a"])
    );
    for deps in [json!(["a", "a"]), json!(["unknown"]), json!(["b"])] {
        both["assignments"][1]["dependsOn"] = deps;
        assert!(schedule(&json!({}), &both).is_err());
    }
}

#[test]
fn history_only_restores_turn_local_identities() {
    let history = json!({"jobs":[
        {"botId":"former","name":"Former","role":"Author","status":"done"},
        {"botId":"temp:x","temporary":true,"name":"X","role":"Audit","status":"done",
         "department":{"id":"archived","name":"Archive","temporary":false}}
    ]});
    let removed = json!({"botId":"former","prompt":"Read","readOnly":true});
    assert!(schedule(&history, &batch(json!([removed]))).is_err());
    let fresh = specialist("temp:new", "Archive");
    assert!(schedule(&history, &batch(json!([fresh]))).is_ok());
    let same = json!({"botId":"a","prompt":"Read","readOnly":true});
    assert!(schedule(&history, &batch(json!([same, same]))).is_err());
}
