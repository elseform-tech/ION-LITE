-- Explicit opt-in only, inside the desktop writer's revision transaction.
CREATE TABLE memory_settings (
    project_id TEXT PRIMARY KEY REFERENCES projects ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK (mode IN ('off','saved','auto')),
    scope_key TEXT NOT NULL CHECK (length(scope_key) = 64 AND scope_key NOT GLOB '*[^a-fA-F0-9]*')
) STRICT;

CREATE TABLE department_memory (
    entry_id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
    project_id TEXT NOT NULL REFERENCES memory_settings ON DELETE CASCADE,
    department_id TEXT NOT NULL,
    fact_key TEXT NOT NULL CHECK (length(fact_key) BETWEEN 1 AND 96),
    content TEXT NOT NULL CHECK (length(CAST(content AS BLOB)) BETWEEN 1 AND 512),
    pinned INTEGER NOT NULL CHECK (pinned IN (0,1)),
    source_job TEXT REFERENCES jobs(job_id) ON DELETE CASCADE,
    digest TEXT CHECK (length(digest) = 64 AND digest NOT GLOB '*[^a-fA-F0-9]*'),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
    FOREIGN KEY (project_id, department_id) REFERENCES departments ON DELETE CASCADE,
    UNIQUE (project_id, department_id, fact_key),
    CHECK ((source_job IS NULL) = (digest IS NULL))
) STRICT;

CREATE INDEX memory_source ON department_memory(source_job) WHERE source_job IS NOT NULL;
CREATE INDEX memory_order ON department_memory(project_id,department_id,pinned DESC,updated_at DESC,entry_id);
CREATE INDEX memory_expiry ON department_memory(project_id,updated_at) WHERE source_job IS NOT NULL AND pinned=0;

-- Keep the last explicitly forgotten digest per fact, never its body or source job.
CREATE TABLE forgotten_facts (
    project_id TEXT NOT NULL,
    department_id TEXT NOT NULL,
    fact_key TEXT NOT NULL CHECK (length(fact_key) BETWEEN 1 AND 96),
    digest TEXT NOT NULL CHECK (length(digest) = 64 AND digest NOT GLOB '*[^a-fA-F0-9]*'),
    PRIMARY KEY (project_id, department_id, fact_key),
    FOREIGN KEY (project_id, department_id) REFERENCES departments ON DELETE CASCADE
) STRICT;
PRAGMA user_version = 4;
