BEGIN IMMEDIATE;
CREATE TABLE profile (
    id INTEGER PRIMARY KEY CHECK(id=1),
    used INTEGER NOT NULL DEFAULT 0,
    legacy_backup TEXT,
    changed_since_import INTEGER NOT NULL DEFAULT 0
);
INSERT INTO profile(id) VALUES(1);
CREATE TABLE projects (
    id TEXT PRIMARY KEY NOT NULL,
    position INTEGER NOT NULL UNIQUE,
    body TEXT NOT NULL CHECK(json_valid(body))
);
CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects ON DELETE CASCADE,
    position INTEGER NOT NULL,
    body TEXT NOT NULL CHECK(json_valid(body)),
    UNIQUE(project_id, position)
);
CREATE TABLE turns (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL REFERENCES tasks ON DELETE CASCADE,
    position INTEGER NOT NULL,
    body TEXT NOT NULL CHECK(json_valid(body)),
    UNIQUE(task_id, position)
);
CREATE TABLE jobs (
    id TEXT PRIMARY KEY NOT NULL,
    turn_id TEXT NOT NULL REFERENCES turns ON DELETE CASCADE,
    position INTEGER NOT NULL,
    body TEXT NOT NULL CHECK(json_valid(body)),
    UNIQUE(turn_id, position)
);
CREATE INDEX job_status ON jobs(turn_id,json_extract(body,'$.status'),position);
CREATE TABLE operations (
    key TEXT PRIMARY KEY NOT NULL,
    fingerprint TEXT NOT NULL,
    result TEXT CHECK(result IS NULL OR json_valid(result))
);
PRAGMA user_version=1;
COMMIT;
BEGIN IMMEDIATE;
ALTER TABLE profile ADD COLUMN source_sha256 TEXT;
PRAGMA user_version=2;
COMMIT;
UPDATE profile SET used=1;
INSERT INTO projects VALUES('p1',0,'{"id":"p1","name":"Northstar","cwd":"/synthetic/northstar","departments":[{"id":"d1","name":"Metrics","description":"Measure latency"}],"bots":[{"id":"research","departmentId":"d1","name":"Research","kind":"research","role":"Read measurements"}],"tasks":[]}');
INSERT INTO tasks VALUES('t1','p1',0,'{"id":"t1","title":"Latency","archived":true,"turns":[]}');
-- Physical insertion order differs from transcript order.
INSERT INTO turns VALUES('u2','t1',1,'{"id":"u2","prompt":"Repeat","access":"approval","status":"working","jobs":[]}');
INSERT INTO turns VALUES('u1','t1',0,'{"id":"u1","prompt":"Read latency","access":"approval","status":"done","text":"Median 18 ms","jobs":[]}');
INSERT INTO jobs VALUES('j1','u1',0,'{"id":"j1","botId":"research","name":"Research","role":"Read measurements","department":{"id":"d1","name":"Metrics"},"prompt":"Read samples","readOnly":true,"status":"done","text":"18 ms"}');
