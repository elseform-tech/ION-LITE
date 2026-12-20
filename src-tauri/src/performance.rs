//! cargo test --release -p ion-lite performance:: -- --ignored --nocapture
use crate::state::{Desktop, Run, id, last};
use serde_json::{Value, json};
use std::{
    fs,
    hint::black_box,
    sync::{Arc, Mutex},
    time::Instant,
};

fn measure<T>(name: &str, mut work: impl FnMut() -> T) {
    drop(work());
    let mut samples = [0; 41];
    for sample in &mut samples {
        let start = Instant::now();
        let result = black_box(work());
        *sample = start.elapsed().as_nanos();
        drop(result);
    }
    samples.sort_unstable();
    println!("{name} n=41 median={}ns p95={}ns", samples[20], samples[38]);
}

#[test]
#[ignore = "local timing benchmark"]
fn desktop_history() {
    for count in [0, 1, 10, 1000] {
        let home = std::env::temp_dir().join(format!("ion-perf-{}", id()));
        fs::create_dir(&home).unwrap();
        let open = || Desktop::open(&home, Value::Null).unwrap();
        println!("turns={count} text=1024 bytes/turn");
        if count == 0 {
            measure("fresh open", || {
                let dir = home.join(id());
                Desktop::open(&dir, Value::Null).unwrap()
            });
        } else {
            let turns: Vec<_> = (0..count).map(|i|json!({"id":i.to_string(),"status":"done","text":"x".repeat(1024),"jobs":[]})).collect();
            open()
                .commit(json!([{"id":"p","departments":[],"tasks":[{"id":"t","turns":turns}]}]))
                .unwrap();
            measure("warm reopen", open);
            let state = Arc::new(Mutex::new(open()));
            let mut d = state.lock().unwrap();
            let task = &mut d.projects[0]["tasks"][0];
            assert_eq!(task["turns"].as_array().unwrap().len(), count);
            last(task)["status"] = json!("working");
            let active = d.projects.clone();
            d.commit(active).unwrap();
            let run = Run::begin(&state, &mut d, "p", "t").unwrap();
            // Local channel sink excludes webview transport and rendering.
            d.channel = Some(tauri::ipc::Channel::new(|_| Ok(())));
            measure("notify", || d.notify());
            let version = d.version.to_string();
            measure("etag hit", || d.snapshot(Some(version.clone())));
            measure("notify + snapshot + JSON", || {
                d.notify();
                serde_json::to_vec(&d.snapshot(None)).unwrap()
            });
            // The external Electron comparison serializes only the project payload.
            let full = || serde_json::to_vec(&d.snapshot(None)["projects"]).unwrap();
            measure("full payload", full);
            println!(
                "full bytes={}",
                serde_json::to_vec(&d.snapshot(None)["projects"])
                    .unwrap()
                    .len()
            );
            drop(d);
            measure("stream update + snapshot + JSON", || {
                let tag = state.lock().unwrap().version.to_string();
                run.change(false, |task| {
                    last(task)["text"] = json!("y".repeat(1024));
                    Ok(())
                })
                .unwrap();
                serde_json::to_vec(&state.lock().unwrap().snapshot(Some(tag))).unwrap()
            });
            let mut tag = state.lock().unwrap().version.to_string();
            let mut seq = 0;
            let mut stream = || {
                seq += 1;
                run.change(false, |task| {
                    last(task)["text"] = json!(format!("{seq:01024}"));
                    Ok(())
                })
                .unwrap();
                let result = state.lock().unwrap().snapshot(Some(tag.clone()));
                tag = result["version"].as_str().unwrap().to_owned();
                serde_json::to_vec(&result["projects"]).unwrap()
            };
            let delta = stream();
            assert_eq!(
                serde_json::from_slice::<Value>(&delta).unwrap()["updates"][0]["turn"]["text"],
                format!("{:01024}", 1)
            );
            println!("delta bytes={}", delta.len());
            measure("stream payload", stream);
            for durable in [false, true] {
                let mut seq = 0;
                measure(
                    if durable {
                        "durable update"
                    } else {
                        "memory update"
                    },
                    || {
                        seq += 1;
                        run.change(durable, |task| {
                            last(task)["text"] = json!(format!("{seq:01024}"));
                            Ok(())
                        })
                        .unwrap()
                    },
                );
            }
            assert_eq!(
                state.lock().unwrap().store.load().unwrap()[0]["tasks"][0]["turns"][count - 1]["text"],
                format!("{:01024}", 42)
            );
        }
        fs::remove_dir_all(home).unwrap();
    }
}
