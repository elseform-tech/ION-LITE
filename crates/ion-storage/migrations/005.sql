-- Install over 003 in the writer's transaction. The writer validates source
-- semantics, retraction, revision fences and retention before committing.
CREATE TABLE memory_settings (
    project_id TEXT PRIMARY KEY REFERENCES projects(project_id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK (mode IN ('off','saved','auto')),
    scope_key TEXT NOT NULL CHECK (length(scope_key)=64 AND instr(scope_key,char(0))=0 AND scope_key NOT GLOB '*[^a-fA-F0-9]*'),
    share_project INTEGER NOT NULL DEFAULT 0 CHECK (share_project IN (0,1)),
    learn_files INTEGER NOT NULL DEFAULT 0 CHECK (learn_files IN (0,1)),
    learn_feedback INTEGER NOT NULL DEFAULT 0 CHECK (learn_feedback IN (0,1)),
    policy_revision INTEGER NOT NULL CHECK (policy_revision>0),
    content_revision INTEGER NOT NULL DEFAULT 0 CHECK (content_revision>=0),
    use_open INTEGER NOT NULL DEFAULT 0 CHECK (use_open IN (0,1)),
    CHECK ((mode='auto') = (learn_files OR learn_feedback)),
    CHECK (mode<>'off' OR use_open=0)
) STRICT;

CREATE TABLE memory_entries (
    entry_id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))) CHECK (length(trim(entry_id))>0 AND instr(entry_id,char(0))=0),
    project_id TEXT NOT NULL REFERENCES memory_settings(project_id) ON DELETE CASCADE,
    department_id TEXT,
    fact_key TEXT NOT NULL CHECK (length(fact_key) BETWEEN 1 AND 96 AND length(trim(fact_key))>0 AND instr(fact_key,char(0))=0),
    category TEXT NOT NULL CHECK (category IN ('decision','convention','preference','fact','lesson','constraint')),
    authority TEXT NOT NULL CHECK (authority IN ('default','requirement','exception')),
    origin TEXT NOT NULL CHECK (origin IN ('manual','user','file','check')),
    content TEXT NOT NULL CHECK (length(CAST(content AS BLOB)) BETWEEN 1 AND 512
        AND length(trim(content,char(9,10,11,12,13,32)))>0 AND instr(content,char(0))=0),
    digest TEXT NOT NULL CHECK (length(digest)=64 AND instr(digest,char(0))=0 AND digest NOT GLOB '*[^a-fA-F0-9]*'),
    pinned INTEGER NOT NULL CHECK (pinned IN (0,1)),
    state TEXT NOT NULL CHECK (state IN ('active','disputed')),
    revision INTEGER NOT NULL CHECK (revision>0),
    updated_at INTEGER NOT NULL CHECK (updated_at>=0),
    expires_at INTEGER CHECK (expires_at>=0),
    UNIQUE (project_id,entry_id),
    FOREIGN KEY (project_id,department_id) REFERENCES departments(project_id,department_id) ON DELETE CASCADE,
    CHECK (authority='default' OR origin IN ('manual','user')),
    CHECK ((expires_at IS NOT NULL) = (pinned=0 AND origin<>'manual' AND category IN ('fact','preference','lesson')))
) STRICT;

CREATE TABLE memory_sources (
    entry_id TEXT NOT NULL,
    source_key TEXT NOT NULL CHECK (length(source_key)=64 AND instr(source_key,char(0))=0 AND source_key NOT GLOB '*[^a-fA-F0-9]*'),
    project_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    turn_id TEXT NOT NULL,
    job_id TEXT,
    evidence_id TEXT,
    observed_at INTEGER NOT NULL CHECK (observed_at>=0),
    PRIMARY KEY (entry_id,source_key),
    FOREIGN KEY (project_id,entry_id) REFERENCES memory_entries(project_id,entry_id) ON DELETE CASCADE,
    FOREIGN KEY (project_id,task_id) REFERENCES tasks(project_id,task_id) ON DELETE CASCADE,
    FOREIGN KEY (task_id,turn_id) REFERENCES turns(task_id,turn_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id,job_id) REFERENCES jobs(turn_id,job_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id,evidence_id) REFERENCES evidence(turn_id,evidence_id) ON DELETE CASCADE
) STRICT;

CREATE TABLE forgotten_facts (
    project_id TEXT NOT NULL REFERENCES memory_settings(project_id) ON DELETE CASCADE,
    department_id TEXT,
    fact_key TEXT NOT NULL CHECK (length(fact_key) BETWEEN 1 AND 96 AND length(trim(fact_key))>0 AND instr(fact_key,char(0))=0),
    digest TEXT NOT NULL CHECK (length(digest)=64 AND instr(digest,char(0))=0 AND digest NOT GLOB '*[^a-fA-F0-9]*'),
    forgotten_revision INTEGER NOT NULL CHECK (forgotten_revision>0),
    FOREIGN KEY (project_id,department_id) REFERENCES departments(project_id,department_id) ON DELETE CASCADE
) STRICT;

CREATE UNIQUE INDEX memory_project_key ON memory_entries(project_id,fact_key) WHERE department_id IS NULL;
CREATE UNIQUE INDEX memory_department_key ON memory_entries(project_id,department_id,fact_key) WHERE department_id IS NOT NULL;
CREATE INDEX memory_order ON memory_entries(project_id,department_id,state,pinned DESC,updated_at DESC,entry_id);
CREATE INDEX memory_expiry ON memory_entries(project_id,expires_at) WHERE expires_at IS NOT NULL;
CREATE INDEX memory_source_task ON memory_sources(project_id,task_id,turn_id);
CREATE INDEX memory_source_job ON memory_sources(turn_id,job_id) WHERE job_id IS NOT NULL;
CREATE INDEX memory_source_evidence ON memory_sources(turn_id,evidence_id) WHERE evidence_id IS NOT NULL;
CREATE UNIQUE INDEX forgotten_project_value ON forgotten_facts(project_id,fact_key,digest) WHERE department_id IS NULL;
CREATE UNIQUE INDEX forgotten_department_value ON forgotten_facts(project_id,department_id,fact_key,digest) WHERE department_id IS NOT NULL;

PRAGMA user_version = 5;
