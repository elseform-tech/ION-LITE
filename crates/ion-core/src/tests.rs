use super::*;

fn send(projects: &mut Value, route: &str, mut data: Value) -> Result<Value> {
    if data["project"].is_null() {
        data["project"] = projects[0]["id"].clone()
    }
    update(
        projects,
        route,
        &data,
        &json!([{"id":"small","efforts":["low"]},{"id":"large","efforts":["high"]}]),
    )
}

fn setup() -> Value {
    let mut projects = json!([]);
    let cwd = env!("CARGO_MANIFEST_DIR");
    let id = send(&mut projects, "/api/project", json!({"cwd":cwd})).unwrap();
    assert_eq!(
        id,
        send(
            &mut projects,
            "/api/project",
            json!({"cwd":format!("{cwd}/.")})
        )
        .unwrap()
    );
    assert_eq!(items(&projects).len(), 1);
    projects
}

#[test]
fn admission_and_chat_lifecycle() {
    let mut p = setup();
    let nested = send(
        &mut p,
        "/api/project",
        json!({"cwd":concat!(env!("CARGO_MANIFEST_DIR"),"/src")}),
    )
    .unwrap();
    let task = send(
        &mut p,
        "/api/turn",
        json!({"prompt":" First line\nmore ","access":"full","model":"small","effort":"low"}),
    )
    .unwrap();
    let chat = &p[0]["tasks"][0];
    assert_eq!(chat["title"], "First line");
    assert_eq!(chat["threads"], json!({}));
    let t = &chat["turns"][0];
    assert_eq!(t["status"], "working");
    assert_eq!(t["access"], "full");
    assert_eq!(t["modelPinned"], true);
    assert_eq!(
        t["resources"],
        json!({"mode":"auto","maxAgents":12,"parallel":6})
    );
    assert!(
        send(
            &mut p,
            "/api/turn",
            json!({"project":nested,"prompt":"nested"})
        )
        .is_err()
    );
    assert!(send(&mut p, "/api/turn", json!({"task":task,"prompt":"overlap"})).is_err());
    assert!(send(&mut p, "/api/chat", json!({"task":task,"archived":true})).is_err());
    send(
        &mut p,
        "/api/resources",
        json!({"resources":{"mode":"lean"}}),
    )
    .unwrap();
    assert_eq!(p[0]["tasks"][0]["turns"][0]["resources"]["mode"], "auto");
    p[0]["tasks"][0]["turns"][0]["status"] = json!("done");
    send(
        &mut p,
        "/api/chat",
        json!({"task":task,"archived":true,"title":"Updated"}),
    )
    .unwrap();
    assert!(
        send(
            &mut p,
            "/api/turn",
            json!({"task":task,"prompt":"archived"})
        )
        .is_err()
    );
    send(
        &mut p,
        "/api/chat",
        json!({"task":task,"archived":false,"pinned":true}),
    )
    .unwrap();
    assert_eq!(
        send(
            &mut p,
            "/api/turn",
            json!({"task":task,"prompt":"continue"})
        )
        .unwrap(),
        task
    );
    assert_eq!(p[0]["tasks"][0]["turns"][1]["resources"]["parallel"], 2);
}

#[test]
fn roster_mentions_and_limits() {
    let mut p = setup();
    let bot = send(
        &mut p,
        "/api/bot",
        json!({"id":"","name":"QA Lab","kind":"qa","role":"Check output","reviewer":true}),
    )
    .unwrap();
    assert_eq!(p[0]["bots"][3]["reviewer"], false);
    let dept = send(
        &mut p,
        "/api/department",
        json!({"name":"Testing","memberIds":[bot]}),
    )
    .unwrap();
    send(
        &mut p,
        "/api/resources",
        json!({"resources":{"mode":"custom","maxAgents":1,"parallel":1}}),
    )
    .unwrap();
    for bad in [
        json!({"mode":"custom","maxAgents":2,"parallel":3}),
        json!({"mode":"lean","maxAgents":2}),
    ] {
        assert!(send(&mut p, "/api/resources", json!({"resources":bad})).is_err())
    }
    for bad in ["@Testing @Design", "@Missing", "@QA Lab @QA"] {
        assert!(send(&mut p, "/api/turn", json!({"prompt":bad})).is_err())
    }
    send(&mut p,"/api/turn",json!({"prompt":"@QA Lab, @testing. @QA Lab: me@example.com @scope/package \"@Missing\" `@QA`\n> @Missing\n~~~js\n@Unknown\n~~~","mentions":[{"id":bot,"name":"QA Lab"}]})).unwrap();
    let turn = &p[0]["tasks"][0]["turns"][0];
    assert_eq!(turn["mentions"], json!([{"id":bot,"name":"QA Lab"}]));
    assert_eq!(
        turn["departmentMentions"],
        json!([{"id":dept,"name":"Testing"}])
    );
}

#[test]
fn incompatible_inherited_pins_are_atomic() {
    let mut p = setup();
    let group = send(
        &mut p,
        "/api/department",
        json!({"name":"Checks","memberIds":["qa"]}),
    )
    .unwrap();
    send(
        &mut p,
        "/api/routing",
        json!({"botId":"qa","model":"","effort":"low"}),
    )
    .unwrap();
    let before = p.clone();
    assert!(
        send(
            &mut p,
            "/api/routing",
            json!({"departmentId":group,"model":"large","effort":""})
        )
        .is_err()
    );
    assert_eq!(before, p);
    send(&mut p, "/api/department", json!({"id":group,"remove":true})).unwrap();
    assert!(p[0]["bots"][3].get("departmentId").is_none());
    send(&mut p, "/api/bot", json!({"id":"qa","remove":true})).unwrap();
    assert_eq!(items(&p[0]["bots"]).len(), 3);
}

#[test]
fn temporary_routing_and_promotion() {
    let mut p = setup();
    send(&mut p, "/api/turn", json!({"prompt":"hello"})).unwrap();
    let turn = &mut p[0]["tasks"][0]["turns"][0];
    let key = turn["id"].clone();
    let job = json!({"temporary":true,"department":{"temporary":true,"id":"tmp"},"name":"Ada","botId":"a","kind":"engineering","role":"Review"});
    turn["jobs"] = json!([job, job]);
    turn["jobs"][1]["botId"] = json!("b");
    let routing = json!({"turnId":key,"departmentId":"tmp","model":"large","effort":""});
    send(&mut p, "/api/routing", routing.clone()).unwrap();
    assert!(
        send(
            &mut p,
            "/api/routing",
            json!({"turnId":key,"botId":"a","model":"","effort":"low"})
        )
        .is_err()
    );
    p[0]["tasks"][0]["turns"][0]["status"] = json!("done");
    assert!(send(&mut p, "/api/routing", routing).is_err());
    let promote = json!({"turnId":key,"temporaryId":"tmp","name":"Audit"});
    let before = p.clone();
    assert!(send(&mut p, "/api/department", promote.clone()).is_err());
    assert_eq!(before, p);
    p[0]["tasks"][0]["turns"][0]["jobs"][1]["name"] = json!("Bea");
    let group = send(&mut p, "/api/department", promote.clone()).unwrap();
    assert_eq!(p[0]["bots"][5]["departmentId"], group);
    assert_ne!(p[0]["bots"][5]["id"], "b");
    assert!(p[0]["departments"][0].get("model").is_none());
    assert!(send(&mut p, "/api/department", promote).is_err());
}

#[test]
fn include_everyone_requires_exact_members_and_counts_each_once() {
    let mut p = setup();
    let dept = send(
        &mut p,
        "/api/department",
        json!({"name":"Delivery","memberIds":["engineering","qa"]}),
    )
    .unwrap();
    let pick = json!({"id":dept,"name":"Delivery","memberIds":["qa","engineering"]});
    let request = json!({"prompt":"@Delivery @QA check this","mentions":[pick]});
    for ids in [
        json!([]),
        json!(false),
        json!(["qa"]),
        json!(["qa", "qa"]),
        json!(["qa", "design"]),
    ] {
        let mut bad = request.clone();
        bad["mentions"][0]["memberIds"] = ids;
        assert!(send(&mut p, "/api/turn", bad).is_err());
    }
    let mut wrong = request.clone();
    wrong["mentions"][0] = json!({"name":"QA","id":"qa","memberIds":["engineering"]});
    assert!(send(&mut p, "/api/turn", wrong).is_err());
    let mut quoted = request.clone();
    quoted["prompt"] = json!("`@Delivery`");
    assert!(send(&mut p, "/api/turn", quoted).is_err());
    let mut stale = p.clone();
    send(
        &mut stale,
        "/api/department",
        json!({"id":dept,"name":"Delivery","memberIds":["qa","design"]}),
    )
    .unwrap();
    assert!(
        send(&mut stale, "/api/turn", request.clone())
            .unwrap_err()
            .contains("membership changed")
    );
    p[0]["resources"] = json!({"mode":"custom","maxAgents":1,"parallel":1});
    assert!(
        send(&mut p, "/api/turn", request.clone())
            .unwrap_err()
            .contains("at least 2")
    );
    let mut normal = p.clone();
    send(
        &mut normal,
        "/api/turn",
        json!({"prompt":"@Delivery check this","mentions":[{"id":dept,"name":"Delivery"}]}),
    )
    .unwrap();
    assert_eq!(normal[0]["tasks"][0]["turns"][0]["mentions"], json!([]));
    p[0]["resources"]["maxAgents"] = json!(2);
    let mut unavailable = p.clone();
    unavailable[0]["bots"][0]["model"] = json!("missing");
    assert!(
        send(&mut unavailable, "/api/turn", request.clone())
            .unwrap_err()
            .contains("@Engineering")
    );
    send(&mut p, "/api/turn", request).unwrap();
    let t = &p[0]["tasks"][0]["turns"][0];
    assert_eq!(
        t["mentions"],
        json!([{"id":"qa","name":"QA"},{"id":"engineering","name":"Engineering"}])
    );
    assert_eq!(
        t["departmentMentions"],
        json!([{"id":dept,"name":"Delivery"}])
    );
}
