//! cargo test --offline --locked -p ion-storage --test desktop_pages disk_pages -- --exact --ignored --nocapture
//! Run benchmarks individually with --exact. Timings exclude rendering and serialization.
use ion_storage::v3::{desktop_read, pages};
use rusqlite::Connection;
use std::{hint::black_box, time::Instant};

fn measure<T>(name: &str, mut read: impl FnMut() -> T) -> T {
    let warmup = read();
    let mut samples = [0; 21];
    for sample in &mut samples {
        let start = Instant::now();
        let result = black_box(read());
        *sample = start.elapsed().as_micros();
        drop(result);
    }
    samples.sort_unstable();
    println!("{name} n=21 median={}us p95={}us", samples[10], samples[19]);
    warmup
}

fn fixture(tasks: usize) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    seed(&db, tasks, 100);
    db
}

fn seed(db: &Connection, tasks: usize, turns_per_task: usize) {
    db.execute_batch("PRAGMA foreign_keys=ON; BEGIN").unwrap();
    db.execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    db.execute_batch(&format!("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
        VALUES(1,'local','g1',0,'epoch','fresh',0);
        INSERT INTO projects VALUES('p',1,0,'/work','key','Sample','auto',3,2,'{{}}',NULL,NULL);
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<{tasks})
        INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
        SELECT 't'||i,'p',i,'chat',0,i=1,'{{}}' FROM n;
        WITH RECURSIVE n(i) AS (SELECT 1 WHERE {turns_per_task}>0 UNION ALL SELECT i+1 FROM n WHERE i<{turns_per_task})
        INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
        SELECT task_id||':'||i,task_id,i,'hello','{{}}','{{}}','approval','legacy','{{}}','terminal','done','none','none','{{}}','sqlite2'
        FROM tasks CROSS JOIN n;")).unwrap();
    db.execute("INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
        SELECT turn_id,1,'event:'||turn_id,'message','chief',json_object('channel','final','text',?1)
        FROM turns", ["x".repeat(1024)]).unwrap();
    db.execute_batch("COMMIT").unwrap();
}

#[test]
fn off_page_event_is_not_materialized() {
    let db = fixture(1);
    // Simulate a damaged reference in the first turn just outside the requested page.
    db.execute_batch(
        "PRAGMA foreign_keys=OFF;
        UPDATE turn_events SET job_id='missing' WHERE turn_id='t1:90';
        PRAGMA foreign_keys=ON;",
    )
    .unwrap();
    let overview = desktop_read::overview(&db).unwrap();
    assert_eq!(overview[0]["tasks"][0]["id"], "t1");
    let chat = desktop_read::chat(&db, "p", "t1", None).unwrap();
    assert_eq!(chat["before"], 91);
    assert_eq!(chat["turns"].as_array().unwrap().len(), 10);
    assert_eq!(
        desktop_read::chat(&db, "p", "t1", Some(91)).unwrap_err(),
        "Missing answer job"
    );
    assert_eq!(desktop_read::load(&db).unwrap_err(), "Missing answer job");
}

#[cfg(unix)]
#[test]
#[ignore = "local desktop projection scaling benchmark"]
fn projection_sizes() {
    use std::{fs, os::unix::fs::DirBuilderExt, time::SystemTime};
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ion-projections-{nonce}"));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    for turns in [0, 1, 10, 1000, 10000] {
        let path = dir.join("profile.sqlite3");
        let db = Connection::open(&path).unwrap();
        seed(&db, 1, turns);
        drop(db);
        let db =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let project = || {
            let overview = desktop_read::overview(&db).unwrap();
            let task = overview[0]["tasks"][0]["id"].as_str().unwrap();
            let chat = desktop_read::chat(&db, "p", task, None).unwrap();
            (overview, chat)
        };
        #[cfg(target_os = "linux")]
        let before = fs::read_to_string("/proc/self/io").ok();
        let (overview, chat) = project();
        #[cfg(target_os = "linux")]
        if let (Some(before), Ok(after)) = (before, fs::read_to_string("/proc/self/io")) {
            // Process counters include cached reads in rchar and any concurrent work.
            // The first proc read itself returns bytes after its counters are sampled.
            for (key, overhead) in [("rchar", before.len() as u64), ("read_bytes", 0)] {
                let counter = |io: &str| {
                    let (_, value) = io
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(name, _)| *name == key)?;
                    value.trim().parse::<u64>().ok()
                };
                if let (Some(start), Some(end)) = (counter(&before), counter(&after))
                    && let Some(delta) =
                        end.checked_sub(start).and_then(|n| n.checked_sub(overhead))
                {
                    println!("turns={turns} first_overview_chat_proc_{key}_delta={delta}");
                }
            }
        }
        assert_eq!(overview[0]["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(chat["hasHistory"], turns != 0);
        assert_eq!(chat["before"].is_null(), turns <= 10);
        let visible = chat["turns"].as_array().unwrap();
        assert_eq!(visible.len(), turns.min(10));
        for (i, turn) in visible.iter().enumerate() {
            assert_eq!(turn["seq"], turns - visible.len() + i + 1);
            assert_eq!(turn["text"].as_str().unwrap().len(), 1024);
        }
        println!(
            "turns={turns} visible={} overview_json_bytes={} chat_json_bytes={}",
            visible.len(),
            serde_json::to_vec(&overview).unwrap().len(),
            serde_json::to_vec(&chat).unwrap().len()
        );
        measure(&format!("warm overview + chat turns={turns}"), project);
        drop(db);
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore = "local desktop projection benchmark"]
fn desktop_pages() {
    let db = fixture(100);
    let bytes: i64 = db
        .query_row(
            "SELECT page_count*page_size FROM pragma_page_count,pragma_page_size",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("tasks=100 turns=10000 events=10000 text=1024 bytes/turn sqlite_bytes={bytes}");

    let (sidebar, chat, messages) = measure("sidebar + latest chat + visible events", || {
        let tx = db.unchecked_transaction().unwrap();
        let sidebar = pages::sidebar(&tx, "p", false, None).unwrap();
        let task = &sidebar[0].cursor.task_id;
        let chat = pages::chat(&tx, "p", task, None).unwrap();
        let messages: Vec<_> = chat
            .iter()
            .map(|t| pages::events(&tx, "p", task, &t.turn_id, 0).unwrap())
            .collect();
        tx.commit().unwrap();
        (sidebar, chat, messages)
    });
    let (overview, latest) = measure("desktop overview + chat", || {
        let overview = desktop_read::overview(&db).unwrap();
        let task = overview[0]["tasks"][0]["id"].as_str().unwrap();
        let latest = desktop_read::chat(&db, "p", task, None).unwrap();
        (overview, latest)
    });
    let full = measure("full desktop", || desktop_read::load(&db).unwrap());
    assert_eq!(overview[0]["tasks"].as_array().unwrap().len(), 50);
    assert_eq!(latest["turns"].as_array().unwrap().len(), 10);
    assert_eq!(sidebar.len(), 50);
    assert_eq!(chat.len(), 10);
    let tasks = full[0]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 100);
    assert!(
        tasks
            .iter()
            .all(|t| t["turns"].as_array().unwrap().len() == 100)
    );
    for (i, turn) in chat.iter().enumerate() {
        let saved = &tasks[0]["turns"][90 + i];
        let mut visible = latest["turns"][i].clone();
        assert_eq!(
            visible.as_object_mut().unwrap().remove("seq").unwrap(),
            90 + i + 1
        );
        assert_eq!(
            visible.as_object_mut().unwrap().remove("activityAfter"),
            Some(serde_json::Value::Null)
        );
        assert_eq!(&visible, saved);
        assert_eq!(saved["id"], turn.turn_id);
        assert_eq!(messages[i].len(), 1);
        let text = messages[i][0].display_text.as_ref().unwrap();
        assert_eq!(text.len(), 1024);
        assert_eq!(saved["text"], *text);
    }
    println!(
        "overview_json_bytes={} chat_json_bytes={} full_json_bytes={} visible_message_bytes=10240",
        serde_json::to_vec(&overview).unwrap().len(),
        serde_json::to_vec(&latest).unwrap().len(),
        serde_json::to_vec(&full).unwrap().len()
    );
}

// Each worker opens an existing database once. Process RSS excludes the fixture
// builder. macOS time reports bytes, GNU time reports KiB.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "disk-backed debug benchmark, requires /usr/bin/time"]
fn disk_pages() {
    use ion_storage::v3::desktop_profile::Profile;
    use std::{
        env, fs,
        os::unix::fs::DirBuilderExt,
        path::PathBuf,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };
    const KEY: &str = "ION_DISK_PAGES_NONCE";
    let path = |nonce: &str| env::temp_dir().join(format!("ion-disk-pages-{nonce}"));
    if let Ok(nonce) = env::var(KEY) {
        assert!(nonce.len() == 32 && nonce.bytes().all(|c| c.is_ascii_hexdigit()));
        let home = path(&nonce);
        assert!(home.join("v3/sandbox/ion.sqlite3").is_file());
        let start = Instant::now();
        let profile = Profile::open(&home).unwrap();
        let open = start.elapsed().as_micros();
        let overview = desktop_read::overview(&profile.db).unwrap();
        let chat = desktop_read::chat(&profile.db, "p", "t1", None).unwrap();
        let ready = start.elapsed().as_micros();
        let projects = overview.as_array().unwrap();
        assert_eq!(
            projects.len(),
            env::var("ION_PAGE_PROJECTS")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        );
        for project in projects {
            let tasks = project["tasks"].as_array().unwrap();
            assert_eq!(tasks.len(), 50);
            assert_eq!(project["moreActive"], true);
            assert!(
                tasks
                    .iter()
                    .all(|t| t["turns"].as_array().is_none_or(Vec::is_empty))
            );
        }
        assert_eq!(chat["turns"].as_array().unwrap().len(), 10);
        let last = &chat["turns"][9];
        assert_eq!(last["text"].as_str().unwrap().len(), 1024);
        assert_eq!(last["activity"].as_array().unwrap().len(), 100);
        assert_eq!(last["activityAfter"], 101);
        let bytes =
            serde_json::to_vec(&overview).unwrap().len() + serde_json::to_vec(&chat).unwrap().len();
        println!("METRICS {open} {ready} {bytes}");
        return;
    }
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let nonce = format!(
        "{:032x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let home = path(&nonce);
    fs::DirBuilder::new().mode(0o700).create(&home).unwrap();
    let home = Temp(home);
    let file = home.0.join("v3/sandbox/ion.sqlite3");
    let size = || fs::metadata(&file).unwrap().len();
    let profile = Profile::open(&home.0).unwrap();
    let empty = size();
    profile
        .db
        .execute_batch(
            "INSERT INTO projects VALUES('p',1,0,'/work','key','Sample','auto',3,2,'{}',NULL,NULL);
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<100)
        INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
        SELECT 't'||i,'p',i,'chat',0,i=1,'{}' FROM n;",
        )
        .unwrap();
    drop(profile);
    println!("fresh process and SQLite connection, warm OS cache, empty_db_bytes={empty}");
    let mut previous = 0;
    for (total, events, projects) in [(1000, 6000, 1), (10000, 20000, 1), (10000, 20000, 20)] {
        let profile = Profile::open(&home.0).unwrap();
        let tx = profile.db.unchecked_transaction().unwrap();
        if projects > 1 {
            // Hold the 9,901-turn chat and both 5,000-event bursts constant.
            tx.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<19)
                INSERT INTO projects SELECT 'p'||i,1,i,'/work'||i,'key'||i,'Sample','auto',3,2,'{}',NULL,NULL FROM n;
                INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
                SELECT p.project_id||':'||t.task_id,p.project_id,t.position,t.title,0,t.pinned,'{}'
                FROM projects p CROSS JOIN tasks t WHERE p.project_id<>'p' AND t.project_id='p'").unwrap();
        } else {
            tx.execute("WITH RECURSIVE n(i) AS (VALUES(?1) UNION ALL SELECT i+1 FROM n WHERE i<?2)
            INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
            SELECT 'u'||i,CASE WHEN i<100 THEN 't'||(i+1) ELSE 't1' END,max(1,i-99),'hello','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2'
            FROM n",[previous+1,total]).unwrap();
            tx.execute("INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
            SELECT turn_id,1,'event:'||turn_id,'message','chief',json_object('channel','final','text',?1)
            FROM turns WHERE CAST(substr(turn_id,2) AS INTEGER)>?2", rusqlite::params!["x".repeat(1024),previous]).unwrap();
            tx.execute("WITH RECURSIVE n(i) AS (VALUES(2) UNION ALL SELECT i+1 FROM n WHERE i<5001)
            INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
            SELECT 'u'||?1,i,'tool:'||?1||':'||i,'activity','chief',json_object('summary','read','status','completed') FROM n",[total]).unwrap();
        }
        tx.commit().unwrap();
        if projects > 1 {
            // Isolate index seeks. These counters exclude joins, JSON and profile validation.
            use rusqlite::StatementStatus;
            for (name, sql, expected) in [
                (
                    "sidebar",
                    "SELECT task_id FROM tasks WHERE project_id='p19' AND archived=0 AND pinned=0 ORDER BY position,task_id LIMIT 51",
                    51,
                ),
                (
                    "chat",
                    "SELECT turn_id FROM turns WHERE task_id='t1' AND seq<=9901 ORDER BY seq DESC LIMIT 11",
                    11,
                ),
                (
                    "events",
                    "SELECT event_id FROM turn_events WHERE turn_id='u10000' AND event_seq>1 ORDER BY event_seq LIMIT 101",
                    101,
                ),
            ] {
                let mut stmt = profile.db.prepare(sql).unwrap();
                let mut rows = stmt.query([]).unwrap();
                let mut count = 0;
                while rows.next().unwrap().is_some() {
                    count += 1;
                }
                drop(rows);
                assert_eq!(count, expected);
                let scans = stmt.get_status(StatementStatus::FullscanStep);
                let sorts = stmt.get_status(StatementStatus::Sort);
                println!("seek={name} rows={count} fullscan_steps={scans} sorts={sorts}");
                assert_eq!((scans, sorts), (0, 0));
            }
        }
        drop(profile);
        let disk = size();
        let mut opens = Vec::new();
        let mut ready = Vec::new();
        let mut reads = Vec::new();
        let mut rss = Vec::new();
        let mut payload = 0;
        for _ in 0..21 {
            let mut cmd = Command::new("/usr/bin/time");
            #[cfg(target_os = "macos")]
            cmd.arg("-l");
            #[cfg(target_os = "linux")]
            cmd.args(["-f", "%M maximum resident set size"]);
            let output = cmd
                .arg(env::current_exe().unwrap())
                .args(["--ignored", "--exact", "disk_pages", "--nocapture"])
                .env(KEY, &nonce)
                .env("ION_PAGE_PROJECTS", projects.to_string())
                .env("LC_ALL", "C")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{stdout} {stderr}");
            let mut fields = stdout
                .split_once("METRICS ")
                .unwrap()
                .1
                .split_whitespace()
                .map(|s| s.parse::<u64>().unwrap());
            let open = fields.next().unwrap();
            let elapsed = fields.next().unwrap();
            opens.push(open);
            ready.push(elapsed);
            reads.push(elapsed - open);
            let bytes = fields.next().unwrap();
            assert!(payload == 0 || bytes == payload);
            payload = bytes;
            let peak = stderr
                .lines()
                .find(|line| line.contains("maximum resident set size"))
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<u64>()
                .unwrap();
            rss.push(if cfg!(target_os = "linux") {
                peak * 1024
            } else {
                peak
            });
        }
        assert_eq!(size(), disk);

        println!(
            "projects={projects} tasks_per_project=100 turns={total} events={events} long_chat={} db_bytes={disk} growth_bytes={} first_page_json_bytes={payload}",
            total - 99,
            disk - empty
        );
        for (name, mut values) in [
            ("open_us", opens),
            ("overview_chat_us", reads),
            ("open_plus_overview_chat_us", ready),
            ("process_peak_rss_bytes", rss),
        ] {
            values.sort_unstable();
            println!("{name} n=21 median={} p95={}", values[10], values[19]);
        }
        previous = total;
    }
}
