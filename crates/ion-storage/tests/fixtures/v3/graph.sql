INSERT INTO projects(project_id,profile_slot,position,workspace_path,workspace_key,name,resource_mode,max_agents,parallel_limit,preferences)
VALUES ('p',1,0,'/p','/p','P','balanced',6,3,'{}'),('q',1,1,'/q','/q','Q','balanced',6,3,'{}');
INSERT INTO departments(project_id,department_id,position,name,name_key,purpose)
VALUES ('p','dept',0,'Metrics','metrics','Measure');
INSERT INTO members(project_id,member_id,position,name,name_key,kind,role,avatar_key,is_reviewer,department_id)
VALUES ('p','research',0,'Research','research','research','Read','research',0,'dept'),
       ('q','research',0,'Research','research','research','Read','research',0,NULL),
       ('p','qa',1,'QA','qa','qa','Check','qa',1,NULL);
INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,last_read_seq,defaults)
VALUES ('t','p',0,'First',0,0,0,'{}'),('other','q',0,'Second',0,0,0,'{}');
INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,review_requirement,review_state,verification_policy,origin,created_at)
VALUES ('u','t',1,'Read','{}','{}','approval','coordinator','{}','running','none','none','{}','native',1),
       ('v','other',1,'Read','{}','{}','approval','coordinator','{}','running','none','none','{}','native',1);
INSERT INTO submissions(project_id,client_operation_id,request_digest,task_id,turn_id,accepted_at)
VALUES ('p','send',lower(hex(zeroblob(32))),'t','u',1);
INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state,created_at)
VALUES ('op','t','u','chief','run','ion_dispatch',lower(hex(zeroblob(32))),'admitted',1);
INSERT INTO jobs(job_id,turn_id,seq,dispatch_id,actor_key,temporary,kind,actor_snapshot,routing,assignment,access,execution_scope,status,review_state,integration,origin,queued_at)
VALUES ('one','u',1,'op','research',0,'worker','{}','{}','Read','read_only','{}','queued','none','none','native',1),
       ('two','u',2,'op','qa',0,'worker','{}','{}','Check','read_only','{}','queued','none','none','native',1);
INSERT INTO job_dependencies(turn_id,job_id,prerequisite_id) VALUES ('u','two','one');
INSERT INTO evidence(evidence_id,turn_id,job_id,ordinal,stage,check_key,scope_key,input_manifest,observed,summary,observed_at)
VALUES ('e','u',NULL,1,'team','check','local','{}','unverified','Pending',1),
       ('f','u','one',1,'team','check','local','{}','unverified','Pending',1);
INSERT INTO sessions(session_id,project_id,task_id,role_key,role_digest,provider,account_ref,endpoint_ref,adapter_ref,workspace_key,access_class,id_kind,provider_session_id,state,verified_at)
VALUES ('s','p','t','chief',lower(hex(zeroblob(32))),'agent','acct','local','a1','/p','read_only','acp','runtime','current',1);
INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,operation_id,kind,actor_key,payload)
VALUES ('u',1,'event','one','op','progress','research','{}'),
       ('v',1,'other-event',NULL,NULL,'message','chief','{}');
