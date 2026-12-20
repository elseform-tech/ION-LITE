-- New generation only. The caller owns the transaction and inserts the profile.
-- Rust validates versioned payload contents, live authority and scheduling policy.

CREATE TABLE profile (
    singleton INTEGER NOT NULL,
    profile_id TEXT NOT NULL CHECK (length(trim(profile_id)) > 0),
    generation_id TEXT NOT NULL CHECK (length(trim(generation_id)) > 0),
    revision INTEGER NOT NULL CHECK (revision >= 0),
    admission_epoch TEXT NOT NULL CHECK (length(trim(admission_epoch)) > 0),
    source_kind TEXT NOT NULL,
    source_digest TEXT CHECK (length(trim(source_digest)) > 0),
    legacy_digest TEXT CHECK (length(trim(legacy_digest)) > 0),
    migration_id TEXT CHECK (length(trim(migration_id)) > 0),
    backup_ref TEXT CHECK (length(trim(backup_ref)) > 0),
    imported_at INTEGER CHECK (imported_at >= 0),
    activated_at INTEGER CHECK (activated_at >= 0),
    first_write_revision INTEGER,
    created_at INTEGER NOT NULL CHECK (created_at >= 0),
    PRIMARY KEY (singleton),
    UNIQUE (profile_id),
    CHECK (singleton = 1),
    CHECK (source_kind IN ('fresh', 'electron', 'sqlite1', 'sqlite2', 'restored')),
    CHECK (source_kind = 'fresh' OR (source_digest IS NOT NULL AND migration_id IS NOT NULL
           AND backup_ref IS NOT NULL AND imported_at IS NOT NULL)),
    CHECK (first_write_revision BETWEEN 1 AND revision)
) STRICT;

CREATE TRIGGER keep_profile BEFORE DELETE ON profile
BEGIN
    SELECT RAISE(ABORT, 'Cannot delete the profile');
END;

CREATE TABLE projects (
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    profile_slot INTEGER NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    workspace_path TEXT NOT NULL CHECK (length(trim(workspace_path)) > 0),
    workspace_key TEXT NOT NULL CHECK (length(trim(workspace_key)) > 0),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    resource_mode TEXT NOT NULL,
    max_agents INTEGER NOT NULL,
    parallel_limit INTEGER NOT NULL,
    preferences TEXT NOT NULL CHECK (json_valid(preferences) AND json_type(preferences) = 'object'),
    created_at INTEGER CHECK (created_at >= 0),
    updated_at INTEGER CHECK (updated_at >= 0),
    PRIMARY KEY (project_id),
    FOREIGN KEY (profile_slot) REFERENCES profile(singleton),
    UNIQUE (position),
    UNIQUE (workspace_key),
    CHECK (profile_slot = 1),
    CHECK (max_agents BETWEEN 1 AND 12),
    CHECK (parallel_limit BETWEEN 1 AND min(6, max_agents)),
    CHECK (resource_mode IN ('auto', 'custom')
        OR (resource_mode = 'lean' AND max_agents = 3 AND parallel_limit = 2)
        OR (resource_mode = 'balanced' AND max_agents = 6 AND parallel_limit = 3)
        OR (resource_mode = 'swarm' AND max_agents = 12 AND parallel_limit = 6))
) STRICT;

CREATE TABLE departments (
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    department_id TEXT NOT NULL CHECK (length(trim(department_id)) > 0),
    position INTEGER NOT NULL CHECK (position >= 0),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    name_key TEXT NOT NULL CHECK (length(trim(name_key)) > 0),
    purpose TEXT NOT NULL,
    model_pin TEXT CHECK (length(trim(model_pin)) > 0),
    effort_pin TEXT CHECK (length(trim(effort_pin)) > 0),
    promotion_key TEXT CHECK (length(trim(promotion_key)) > 0),
    PRIMARY KEY (project_id, department_id),
    FOREIGN KEY (project_id) REFERENCES projects(project_id) ON DELETE CASCADE,
    UNIQUE (project_id, position),
    UNIQUE (project_id, name_key)
) STRICT;

CREATE TABLE members (
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    member_id TEXT NOT NULL CHECK (length(trim(member_id)) > 0),
    position INTEGER NOT NULL CHECK (position >= 0),
    department_id TEXT CHECK (length(trim(department_id)) > 0),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    name_key TEXT NOT NULL CHECK (length(trim(name_key)) > 0),
    kind TEXT NOT NULL,
    role TEXT NOT NULL,
    avatar_key TEXT NOT NULL CHECK (length(trim(avatar_key)) > 0),
    is_reviewer INTEGER NOT NULL CHECK (is_reviewer IN (0, 1)),
    model_pin TEXT CHECK (length(trim(model_pin)) > 0),
    effort_pin TEXT CHECK (length(trim(effort_pin)) > 0),
    promotion_key TEXT CHECK (length(trim(promotion_key)) > 0),
    PRIMARY KEY (project_id, member_id),
    FOREIGN KEY (project_id) REFERENCES projects(project_id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, department_id) REFERENCES departments(project_id, department_id),
    UNIQUE (project_id, position),
    UNIQUE (project_id, name_key)
) STRICT;

CREATE TABLE tasks (
    task_id TEXT NOT NULL CHECK (length(trim(task_id)) > 0),
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    position INTEGER NOT NULL CHECK (position >= 0),
    title TEXT NOT NULL,
    archived INTEGER NOT NULL CHECK (archived IN (0, 1)),
    pinned INTEGER NOT NULL CHECK (pinned IN (0, 1)),
    last_read_seq INTEGER NOT NULL DEFAULT 0 CHECK (last_read_seq >= 0),
    last_activity_at INTEGER CHECK (last_activity_at >= 0),
    created_at INTEGER CHECK (created_at >= 0),
    defaults TEXT NOT NULL CHECK (json_valid(defaults) AND json_type(defaults) = 'object'),
    PRIMARY KEY (task_id),
    FOREIGN KEY (project_id) REFERENCES projects(project_id) ON DELETE CASCADE,
    UNIQUE (project_id, task_id),
    UNIQUE (project_id, position),
    CHECK (archived + pinned <= 1)
) STRICT;

CREATE TABLE sessions (
    session_id TEXT NOT NULL CHECK (length(trim(session_id)) > 0),
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    task_id TEXT NOT NULL CHECK (length(trim(task_id)) > 0),
    role_key TEXT NOT NULL CHECK (length(trim(role_key)) > 0),
    member_id TEXT CHECK (length(trim(member_id)) > 0),
    role_digest TEXT CHECK (length(trim(role_digest)) > 0),
    provider TEXT CHECK (length(trim(provider)) > 0),
    account_ref TEXT CHECK (length(trim(account_ref)) > 0),
    endpoint_ref TEXT CHECK (length(trim(endpoint_ref)) > 0),
    adapter_ref TEXT CHECK (length(trim(adapter_ref)) > 0),
    workspace_key TEXT CHECK (length(trim(workspace_key)) > 0),
    access_class TEXT CHECK (length(trim(access_class)) > 0),
    id_kind TEXT NOT NULL,
    provider_session_id TEXT NOT NULL CHECK (length(trim(provider_session_id)) > 0),
    state TEXT NOT NULL,
    mapped_from_id TEXT CHECK (length(trim(mapped_from_id)) > 0),
    verified_at INTEGER CHECK (verified_at >= 0),
    last_used_at INTEGER CHECK (last_used_at >= 0),
    PRIMARY KEY (session_id),
    FOREIGN KEY (project_id, task_id) REFERENCES tasks(project_id, task_id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, member_id) REFERENCES members(project_id, member_id),
    FOREIGN KEY (task_id, mapped_from_id) REFERENCES sessions(task_id, session_id),
    UNIQUE (task_id, session_id),
    CHECK (id_kind IN ('acp', 'codex_native')),
    CHECK (state IN ('current', 'inactive', 'unverified', 'revoked')),
    CHECK (mapped_from_id <> session_id),
    CHECK (mapped_from_id IS NULL OR (id_kind = 'acp' AND verified_at IS NOT NULL)),
    CHECK (state IN ('inactive', 'unverified') OR (
        role_digest IS NOT NULL AND provider IS NOT NULL AND account_ref IS NOT NULL
        AND endpoint_ref IS NOT NULL AND adapter_ref IS NOT NULL AND workspace_key IS NOT NULL
        AND access_class IS NOT NULL)),
    CHECK (state <> 'current' OR (id_kind = 'acp' AND verified_at IS NOT NULL
        AND ((role_key = 'chief' AND member_id IS NULL)
          OR (role_key <> 'chief' AND member_id IS NOT NULL))))
) STRICT;

CREATE TABLE turns (
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    task_id TEXT NOT NULL CHECK (length(trim(task_id)) > 0),
    seq INTEGER NOT NULL CHECK (seq >= 1),
    prompt TEXT NOT NULL,
    recipients TEXT NOT NULL CHECK (json_valid(recipients) AND json_type(recipients) = 'object'),
    limits TEXT NOT NULL CHECK (json_valid(limits) AND json_type(limits) = 'object'),
    access TEXT NOT NULL,
    route TEXT NOT NULL,
    routing TEXT NOT NULL CHECK (json_valid(routing) AND json_type(routing) = 'object'),
    phase TEXT NOT NULL,
    outcome TEXT,
    reason_code TEXT,
    review_requirement TEXT NOT NULL,
    review_state TEXT NOT NULL,
    verification_policy TEXT NOT NULL CHECK (json_valid(verification_policy) AND json_type(verification_policy) = 'object'),
    created_at INTEGER CHECK (created_at >= 0),
    started_at INTEGER CHECK (started_at >= 0),
    ended_at INTEGER CHECK (ended_at >= 0),
    origin TEXT NOT NULL,
    PRIMARY KEY (turn_id),
    FOREIGN KEY (task_id) REFERENCES tasks(task_id) ON DELETE CASCADE,
    UNIQUE (task_id, seq),
    UNIQUE (task_id, turn_id),
    CHECK (access IN ('approval', 'full', 'legacy_unknown')),
    CHECK (route IN ('pending', 'coordinator', 'solo', 'legacy')),
    CHECK (phase IN ('admitted', 'running', 'waiting', 'reviewing', 'terminal')),
    CHECK ((phase = 'terminal') = (outcome IS NOT NULL)),
    CHECK (outcome IN ('done', 'partial', 'failed', 'stopped')),
    CHECK (review_requirement IN ('undetermined', 'none', 'required')),
    CHECK (review_state IN ('none', 'pending', 'pass', 'changes', 'incomplete', 'superseded')),
    CHECK (origin IN ('native', 'electron', 'sqlite1', 'sqlite2')),
    CHECK (origin <> 'native' OR (created_at IS NOT NULL
        AND (phase <> 'terminal' OR ended_at IS NOT NULL))),
    CHECK (access <> 'legacy_unknown' OR phase = 'terminal')
) STRICT;

CREATE TABLE submissions (
    project_id TEXT NOT NULL CHECK (length(trim(project_id)) > 0),
    client_operation_id TEXT NOT NULL CHECK (length(trim(client_operation_id)) > 0),
    request_digest TEXT NOT NULL CHECK (length(trim(request_digest)) > 0),
    task_id TEXT NOT NULL CHECK (length(trim(task_id)) > 0),
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    accepted_at INTEGER NOT NULL CHECK (accepted_at >= 0),
    PRIMARY KEY (project_id, client_operation_id),
    UNIQUE (turn_id),
    FOREIGN KEY (project_id, task_id) REFERENCES tasks(project_id, task_id),
    FOREIGN KEY (task_id, turn_id) REFERENCES turns(task_id, turn_id) ON DELETE CASCADE
) STRICT;

CREATE TABLE operations (
    operation_id TEXT NOT NULL CHECK (length(trim(operation_id)) > 0),
    task_id TEXT NOT NULL CHECK (length(trim(task_id)) > 0),
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    principal_key TEXT NOT NULL CHECK (length(trim(principal_key)) > 0),
    caller_job_id TEXT CHECK (length(trim(caller_job_id)) > 0),
    logical_id TEXT NOT NULL CHECK (length(trim(logical_id)) > 0),
    tool_name TEXT NOT NULL CHECK (length(trim(tool_name)) > 0),
    args_digest TEXT NOT NULL CHECK (length(trim(args_digest)) > 0),
    state TEXT NOT NULL,
    result TEXT CHECK (result IS NULL OR (json_valid(result) AND json_type(result) = 'object')),
    error_code TEXT,
    created_at INTEGER CHECK (created_at >= 0),
    started_at INTEGER CHECK (started_at >= 0),
    ended_at INTEGER CHECK (ended_at >= 0),
    recovery_of TEXT CHECK (length(trim(recovery_of)) > 0),
    reconciliation TEXT CHECK (reconciliation IS NULL OR (json_valid(reconciliation) AND json_type(reconciliation) = 'object')),
    PRIMARY KEY (operation_id),
    FOREIGN KEY (task_id, turn_id) REFERENCES turns(task_id, turn_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id, caller_job_id) REFERENCES jobs(turn_id, job_id),
    FOREIGN KEY (task_id, recovery_of) REFERENCES operations(task_id, operation_id),
    UNIQUE (turn_id, operation_id),
    UNIQUE (task_id, operation_id),
    UNIQUE (turn_id, principal_key, logical_id),
    CHECK ((caller_job_id IS NULL AND principal_key = 'chief')
        OR (caller_job_id IS NOT NULL AND principal_key = 'job/' || caller_job_id)),
    CHECK (state IN ('admitted', 'running', 'succeeded', 'failed', 'cancelled', 'unknown', 'legacy_receipt')),
    CHECK (state NOT IN ('succeeded', 'failed', 'cancelled') OR result IS NOT NULL),
    CHECK (recovery_of <> operation_id)
) STRICT;

CREATE TABLE jobs (
    job_id TEXT NOT NULL CHECK (length(trim(job_id)) > 0),
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    seq INTEGER NOT NULL CHECK (seq >= 1),
    dispatch_id TEXT CHECK (length(trim(dispatch_id)) > 0),
    actor_key TEXT NOT NULL CHECK (length(trim(actor_key)) > 0),
    temporary INTEGER NOT NULL CHECK (temporary IN (0, 1)),
    kind TEXT NOT NULL,
    actor_snapshot TEXT NOT NULL CHECK (json_valid(actor_snapshot) AND json_type(actor_snapshot) = 'object'),
    routing TEXT NOT NULL CHECK (json_valid(routing) AND json_type(routing) = 'object'),
    assignment TEXT NOT NULL,
    access TEXT NOT NULL,
    execution_scope TEXT NOT NULL CHECK (json_valid(execution_scope) AND json_type(execution_scope) = 'object'),
    status TEXT NOT NULL,
    report TEXT,
    error_code TEXT,
    review_state TEXT NOT NULL,
    review_summary TEXT,
    work_ref TEXT CHECK (length(trim(work_ref)) > 0),
    integration TEXT NOT NULL,
    legacy_refs TEXT CHECK (legacy_refs IS NULL OR (json_valid(legacy_refs) AND json_type(legacy_refs) = 'object')),
    origin TEXT NOT NULL,
    queued_at INTEGER CHECK (queued_at >= 0),
    started_at INTEGER CHECK (started_at >= 0),
    ended_at INTEGER CHECK (ended_at >= 0),
    PRIMARY KEY (job_id),
    FOREIGN KEY (turn_id) REFERENCES turns(turn_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id, dispatch_id) REFERENCES operations(turn_id, operation_id),
    UNIQUE (turn_id, seq),
    UNIQUE (turn_id, job_id),
    CHECK (kind IN ('worker', 'peer', 'reviewer')),
    CHECK (access IN ('read_only', 'approval', 'full', 'isolated', 'legacy_unknown')),
    CHECK (status IN ('queued', 'running', 'waiting', 'done', 'failed', 'skipped', 'stopped')),
    CHECK (review_state IN ('none', 'pending', 'pass', 'changes', 'incomplete', 'superseded')),
    CHECK (integration IN ('none', 'staged', 'checking', 'installed', 'rolled_back', 'recovery')),
    CHECK (integration NOT IN ('staged', 'recovery') OR work_ref IS NOT NULL),
    CHECK (origin IN ('native', 'electron', 'sqlite1', 'sqlite2')),
    CHECK (origin <> 'native' OR (
        dispatch_id IS NOT NULL AND queued_at IS NOT NULL AND access <> 'legacy_unknown'
        AND (status IN ('queued', 'running', 'waiting') OR ended_at IS NOT NULL)
        AND (kind = 'worker' OR access = 'read_only')
        AND (kind <> 'reviewer' OR temporary = 0)))
) STRICT;

CREATE TABLE job_dependencies (
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    job_id TEXT NOT NULL CHECK (length(trim(job_id)) > 0),
    prerequisite_id TEXT NOT NULL CHECK (length(trim(prerequisite_id)) > 0),
    PRIMARY KEY (turn_id, job_id, prerequisite_id),
    FOREIGN KEY (turn_id, job_id) REFERENCES jobs(turn_id, job_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id, prerequisite_id) REFERENCES jobs(turn_id, job_id),
    CHECK (job_id <> prerequisite_id)
) STRICT;

CREATE TABLE evidence (
    evidence_id TEXT NOT NULL CHECK (length(trim(evidence_id)) > 0),
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    job_id TEXT CHECK (length(trim(job_id)) > 0),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 1),
    stage TEXT NOT NULL,
    check_key TEXT NOT NULL CHECK (length(trim(check_key)) > 0),
    scope_key TEXT NOT NULL CHECK (length(trim(scope_key)) > 0),
    input_manifest TEXT NOT NULL CHECK (json_valid(input_manifest) AND json_type(input_manifest) = 'object'),
    input_digest TEXT CHECK (length(trim(input_digest)) > 0),
    observed TEXT NOT NULL,
    summary TEXT NOT NULL,
    artifact_ref TEXT CHECK (length(trim(artifact_ref)) > 0),
    artifact_digest TEXT CHECK (length(trim(artifact_digest)) > 0),
    observed_at INTEGER CHECK (observed_at >= 0),
    supersedes_id TEXT CHECK (length(trim(supersedes_id)) > 0),
    PRIMARY KEY (evidence_id),
    FOREIGN KEY (turn_id) REFERENCES turns(turn_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id, job_id) REFERENCES jobs(turn_id, job_id),
    FOREIGN KEY (turn_id, supersedes_id) REFERENCES evidence(turn_id, evidence_id),
    UNIQUE (turn_id, evidence_id),
    UNIQUE (job_id, ordinal),
    CHECK (stage IN ('checkpoint', 'team', 'independent', 'legacy')),
    CHECK (observed IN ('pass', 'fail', 'blocked', 'unverified', 'superseded')),
    CHECK (observed <> 'pass' OR stage = 'legacy' OR input_digest IS NOT NULL),
    CHECK ((artifact_ref IS NULL) = (artifact_digest IS NULL)),
    CHECK (supersedes_id <> evidence_id)
) STRICT;

CREATE TABLE turn_events (
    turn_id TEXT NOT NULL CHECK (length(trim(turn_id)) > 0),
    event_seq INTEGER NOT NULL CHECK (event_seq >= 1),
    event_id TEXT NOT NULL CHECK (length(trim(event_id)) > 0),
    job_id TEXT CHECK (length(trim(job_id)) > 0),
    operation_id TEXT CHECK (length(trim(operation_id)) > 0),
    relates_to_id TEXT CHECK (length(trim(relates_to_id)) > 0),
    kind TEXT NOT NULL,
    actor_key TEXT NOT NULL CHECK (length(trim(actor_key)) > 0),
    recorded_at INTEGER CHECK (recorded_at >= 0),
    payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
    PRIMARY KEY (turn_id, event_seq),
    UNIQUE (event_id),
    UNIQUE (turn_id, event_id),
    FOREIGN KEY (turn_id) REFERENCES turns(turn_id) ON DELETE CASCADE,
    FOREIGN KEY (turn_id, job_id) REFERENCES jobs(turn_id, job_id),
    FOREIGN KEY (turn_id, operation_id) REFERENCES operations(turn_id, operation_id),
    FOREIGN KEY (turn_id, relates_to_id) REFERENCES turn_events(turn_id, event_id),
    CHECK (relates_to_id <> event_id),
    CHECK (kind IN ('message', 'progress', 'activity', 'decision', 'finding', 'help', 'resolution',
                    'question_status', 'promotion', 'recovery', 'legacy'))
) STRICT;

CREATE UNIQUE INDEX department_promotion ON departments(project_id, promotion_key) WHERE promotion_key IS NOT NULL;
CREATE UNIQUE INDEX member_promotion ON members(project_id, promotion_key) WHERE promotion_key IS NOT NULL;
CREATE UNIQUE INDEX configured_reviewer ON members(project_id) WHERE is_reviewer = 1;
CREATE UNIQUE INDEX current_binding ON sessions(
    task_id, role_key, role_digest, provider, account_ref, endpoint_ref, adapter_ref,
    workspace_key, access_class, id_kind
) WHERE state = 'current';
CREATE UNIQUE INDEX exclusive_runtime_thread ON sessions(
    provider, account_ref, endpoint_ref, id_kind, provider_session_id
) WHERE state = 'current';
CREATE UNIQUE INDEX active_task_turn ON turns(task_id) WHERE phase <> 'terminal';
CREATE UNIQUE INDEX recovery_successor ON operations(recovery_of) WHERE recovery_of IS NOT NULL;
CREATE UNIQUE INDEX chief_evidence ON evidence(turn_id, ordinal) WHERE job_id IS NULL;

CREATE INDEX member_group_order ON members(project_id, department_id, position);
CREATE INDEX task_sidebar ON tasks(project_id, archived, pinned DESC, position, task_id);
CREATE INDEX member_sessions ON sessions(project_id, member_id);
CREATE INDEX session_origin ON sessions(task_id, mapped_from_id);
CREATE INDEX operation_caller ON operations(turn_id, caller_job_id);
CREATE INDEX operation_recovery ON operations(task_id, recovery_of);
CREATE INDEX operation_open ON operations(state, turn_id, operation_id) WHERE state IN ('admitted', 'running', 'unknown');
CREATE INDEX job_operation ON jobs(turn_id, dispatch_id, seq);
CREATE INDEX job_status ON jobs(turn_id, status, seq);
CREATE INDEX dependency_reverse ON job_dependencies(turn_id, prerequisite_id, job_id);
CREATE INDEX evidence_scope ON evidence(turn_id, scope_key, stage, observed_at DESC);
CREATE INDEX evidence_previous ON evidence(turn_id, supersedes_id) WHERE supersedes_id IS NOT NULL;
CREATE INDEX event_job ON turn_events(turn_id, job_id, event_seq);
CREATE INDEX event_operation ON turn_events(turn_id, operation_id, event_seq);
CREATE INDEX event_relation ON turn_events(turn_id, relates_to_id, event_seq);

-- Enforce identity even where an unreferenced row has no child foreign key.
CREATE TRIGGER fixed_profile BEFORE UPDATE OF profile_id ON profile
WHEN OLD.profile_id <> NEW.profile_id
BEGIN SELECT RAISE(ABORT, 'Profile identity is immutable'); END;

CREATE TRIGGER fixed_project BEFORE UPDATE OF project_id ON projects
WHEN OLD.project_id <> NEW.project_id
BEGIN SELECT RAISE(ABORT, 'Project identity is immutable'); END;

CREATE TRIGGER fixed_department BEFORE UPDATE OF project_id, department_id ON departments
WHEN (OLD.project_id, OLD.department_id) <> (NEW.project_id, NEW.department_id)
BEGIN SELECT RAISE(ABORT, 'Department identity is immutable'); END;

CREATE TRIGGER fixed_member BEFORE UPDATE OF project_id, member_id ON members
WHEN (OLD.project_id, OLD.member_id) <> (NEW.project_id, NEW.member_id)
BEGIN SELECT RAISE(ABORT, 'Member identity is immutable'); END;

CREATE TRIGGER fixed_task BEFORE UPDATE OF project_id, task_id ON tasks
WHEN (OLD.project_id, OLD.task_id) <> (NEW.project_id, NEW.task_id)
BEGIN SELECT RAISE(ABORT, 'Task identity is immutable'); END;

CREATE TRIGGER fixed_session BEFORE UPDATE ON sessions
WHEN (OLD.session_id, OLD.project_id, OLD.task_id, OLD.role_key, OLD.id_kind)
      <> (NEW.session_id, NEW.project_id, NEW.task_id, NEW.role_key, NEW.id_kind)
      OR OLD.member_id IS NOT NEW.member_id
      OR (OLD.state = 'revoked' AND NEW.state <> 'revoked')
BEGIN SELECT RAISE(ABORT, 'Invalid session identity or reactivation'); END;

CREATE TRIGGER native_origin_insert BEFORE INSERT ON sessions
WHEN NEW.mapped_from_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM sessions WHERE task_id = NEW.task_id AND session_id = NEW.mapped_from_id
      AND id_kind = 'codex_native' AND role_key = NEW.role_key AND member_id IS NEW.member_id
)
BEGIN SELECT RAISE(ABORT, 'Expected a native session for the same role'); END;

CREATE TRIGGER native_origin_update BEFORE UPDATE OF mapped_from_id ON sessions
WHEN NEW.mapped_from_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM sessions WHERE task_id = NEW.task_id AND session_id = NEW.mapped_from_id
      AND id_kind = 'codex_native' AND role_key = NEW.role_key AND member_id IS NEW.member_id
)
BEGIN SELECT RAISE(ABORT, 'Expected a native session for the same role'); END;

CREATE TRIGGER fixed_turn BEFORE UPDATE ON turns
WHEN (OLD.turn_id, OLD.task_id, OLD.seq) <> (NEW.turn_id, NEW.task_id, NEW.seq)
     OR (OLD.phase = 'terminal' AND NEW.phase <> 'terminal')
BEGIN SELECT RAISE(ABORT, 'Invalid turn identity or restart'); END;

CREATE TRIGGER fixed_submission BEFORE UPDATE ON submissions
BEGIN SELECT RAISE(ABORT, 'Submission receipts are immutable'); END;

CREATE TRIGGER fixed_operation BEFORE UPDATE ON operations
WHEN (OLD.operation_id, OLD.task_id, OLD.turn_id, OLD.principal_key, OLD.logical_id, OLD.tool_name, OLD.args_digest)
     <> (NEW.operation_id, NEW.task_id, NEW.turn_id, NEW.principal_key, NEW.logical_id, NEW.tool_name, NEW.args_digest)
     OR OLD.recovery_of IS NOT NEW.recovery_of
     OR (OLD.state IN ('succeeded', 'failed', 'cancelled', 'legacy_receipt') AND OLD.state <> NEW.state)
BEGIN SELECT RAISE(ABORT, 'Invalid operation identity or restart'); END;

CREATE TRIGGER fixed_job BEFORE UPDATE ON jobs
WHEN (OLD.turn_id, OLD.job_id, OLD.seq, OLD.actor_key) <> (NEW.turn_id, NEW.job_id, NEW.seq, NEW.actor_key)
     OR OLD.dispatch_id IS NOT NEW.dispatch_id
     OR (OLD.status IN ('done', 'failed', 'skipped', 'stopped') AND OLD.status <> NEW.status)
BEGIN SELECT RAISE(ABORT, 'Invalid job identity or restart'); END;

CREATE TRIGGER fixed_dependency BEFORE UPDATE ON job_dependencies
BEGIN SELECT RAISE(ABORT, 'Dependency identities are immutable'); END;

CREATE TRIGGER fixed_evidence BEFORE UPDATE ON evidence
BEGIN SELECT RAISE(ABORT, 'Append a superseding observation'); END;

CREATE TRIGGER fixed_event BEFORE UPDATE OF turn_id, event_id, event_seq, relates_to_id ON turn_events
WHEN (OLD.turn_id, OLD.event_id, OLD.event_seq) <> (NEW.turn_id, NEW.event_id, NEW.event_seq)
     OR OLD.relates_to_id IS NOT NEW.relates_to_id
BEGIN SELECT RAISE(ABORT, 'Event identity and order are immutable'); END;

CREATE TRIGGER earlier_event BEFORE INSERT ON turn_events
WHEN NEW.relates_to_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM turn_events WHERE turn_id = NEW.turn_id
      AND event_id = NEW.relates_to_id AND event_seq < NEW.event_seq
)
BEGIN SELECT RAISE(ABORT, 'Expected an earlier event in this turn'); END;

PRAGMA user_version = 3;
