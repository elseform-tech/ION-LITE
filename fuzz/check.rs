use ion_core::scheduler::plan;
use serde_json::{Value, json};

pub fn dispatch(case: &Value) -> bool {
    let project = json!({"bots":[
        {"id":"a","name":"Alice","role":"Write"},
        {"id":"b","name":"Bob","role":"Design"},
        {"id":"c","name":"Carol","role":"Research"},
        {"id":"qa","name":"QA","role":"Review","reviewer":true}
    ]});
    let turn = &case["turn"];
    let args = &case["args"];
    let Ok(jobs) = plan(&project, turn, args, &json!([])) else {
        return false;
    };
    let history = turn["jobs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let peers = turn["exchanges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "peer")
        .count();
    assert!(turn["dispatchCalls"].as_u64().unwrap_or(0) < 6);
    assert!(history.len() + jobs.len() + peers <= 12);
    let mut participants: std::collections::HashSet<_> = history
        .iter()
        .map(|j| j["botId"].as_str().unwrap())
        .collect();
    let batch = args["assignments"].as_array().unwrap();
    assert!(!batch.is_empty());
    assert_eq!(
        jobs.len(),
        batch.len() + usize::from(args.get("review").is_some())
    );
    let mut earlier = vec![];
    for (index, job) in jobs.iter().enumerate() {
        let id = &job["botId"];
        assert!(!earlier.contains(id));
        participants.insert(id.as_str().unwrap());
        for dep in job["dependsOn"].as_array().unwrap() {
            assert!(earlier.contains(dep));
        }
        assert_eq!(job["review"], index == batch.len());
        assert_eq!(job["reviewOnly"], job["readOnly"]);
        if index == batch.len() {
            assert_eq!(id, "qa");
            assert_eq!(job["readOnly"], true);
            assert_eq!(job["dependsOn"].as_array().unwrap(), &earlier);
        } else {
            assert_eq!(id, &batch[index]["botId"]);
            let a = &batch[index];
            assert_eq!(
                job["readOnly"],
                a["readOnly"] == true || a["reviewOnly"] == true
            );
        }
        earlier.push(id.clone());
    }
    assert!(participants.len() as u64 <= turn["resources"]["maxAgents"].as_u64().unwrap_or(12));
    true
}
