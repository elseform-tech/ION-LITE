#[path = "../../../fuzz/check.rs"]
mod check;

use serde_json::{Value, json};
use std::{fs, path::Path};

#[test]
fn replay_dispatch_seeds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpus/dispatch");
    let mut seeds: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    seeds.sort();
    assert!(!seeds.is_empty());
    for path in seeds {
        let case: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("accept-") || name.starts_with("reject-"));
        assert_eq!(
            check::dispatch(&case),
            name.starts_with("accept-"),
            "{name}"
        );
    }
}

#[test]
fn seeded_dependencies_and_limits() {
    // Enumerate the nine possible dependency edges among three workers.
    // The seed is a bit mask, so every failing graph has a stable reproducer.
    for seed in 0..512 {
        let mut valid = true;
        let ids = ["a", "b", "c"];
        let mut batch = vec![];
        for (i, id) in ids.iter().enumerate() {
            let mut deps = vec![];
            for (j, prior) in ids.iter().enumerate() {
                if seed & (1 << (3 * i + j)) != 0 {
                    valid &= j < i;
                    deps.push(prior);
                }
            }
            batch.push(json!({"botId":id,"prompt":"Inspect","dependsOn":deps,"readOnly":i==1}));
        }
        let mut case = json!({"args":{"operationId":"seed","assignments":batch,
            "review":{"botId":"qa","prompt":"Verify"}}});
        assert_eq!(check::dispatch(&case), valid, "seed {seed}");
        if !valid {
            continue;
        }
        for max in [3, 4, 12] {
            for calls in [5, 6] {
                for peers in [0, 1] {
                    case["turn"] = json!({"resources":{"maxAgents":max},"dispatchCalls":calls,
                        "jobs":vec![json!({"botId":"a","status":"done"});8],
                        "exchanges":vec![json!({"kind":"peer"});peers]});
                    assert_eq!(
                        check::dispatch(&case),
                        max >= 4 && calls < 6 && peers == 0,
                        "seed {seed}, {case}"
                    );
                }
            }
        }
        case["turn"] = json!({});
        case["args"]["review"]["readOnly"] = json!(false);
        assert!(!check::dispatch(&case), "writable review at seed {seed}");
    }
}
