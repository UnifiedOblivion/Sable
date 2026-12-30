-- A made-up T3 Code v2 profile the size of a well used one, for tests and the
-- working desktop measurement. The columns stand in T3's own order and the
-- indexes the observer can use have T3's names, so a query costs what it
-- costs there. Every row is invented.
PRAGMA journal_mode=WAL;
PRAGMA synchronous=OFF;
PRAGMA recursive_triggers=OFF;
CREATE TABLE projection_projects(
 project_id TEXT PRIMARY KEY,title TEXT NOT NULL,workspace_root TEXT NOT NULL,scripts_json TEXT NOT NULL,
 created_at TEXT NOT NULL,updated_at TEXT NOT NULL,deleted_at TEXT);
CREATE TABLE orchestration_v2_projection_threads(
 thread_id TEXT PRIMARY KEY,project_id TEXT NOT NULL,title TEXT NOT NULL,default_provider TEXT NOT NULL,
 runtime_mode TEXT NOT NULL,interaction_mode TEXT NOT NULL,active_provider_thread_id TEXT,
 created_at TEXT NOT NULL,updated_at TEXT NOT NULL,archived_at TEXT,deleted_at TEXT,payload_json TEXT NOT NULL);
CREATE TABLE orchestration_v2_projection_runs(
 run_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,ordinal INTEGER NOT NULL,provider TEXT NOT NULL,
 provider_thread_id TEXT,status TEXT NOT NULL,requested_at TEXT NOT NULL,completed_at TEXT,
 payload_json TEXT NOT NULL,provider_instance_id TEXT);
CREATE UNIQUE INDEX orchestration_v2_projection_runs_thread_ordinal_idx
 ON orchestration_v2_projection_runs(thread_id,ordinal);
CREATE INDEX orchestration_v2_projection_runs_recovery_idx
 ON orchestration_v2_projection_runs(status,thread_id)
 WHERE status IN ('queued','preparing','starting','running','waiting');
CREATE TABLE orchestration_v2_projection_provider_threads(
 provider_thread_id TEXT PRIMARY KEY,thread_id TEXT,driver TEXT,payload_json TEXT NOT NULL);
CREATE TABLE orchestration_v2_projection_runtime_requests(
 runtime_request_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,node_id TEXT NOT NULL,provider_turn_id TEXT,
 kind TEXT NOT NULL,status TEXT NOT NULL,created_at TEXT NOT NULL,resolved_at TEXT,payload_json TEXT NOT NULL);
CREATE INDEX orchestration_v2_projection_runtime_requests_thread_status_idx
 ON orchestration_v2_projection_runtime_requests(thread_id,status);
CREATE TABLE orchestration_v2_projection_subagents(
 subagent_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,run_id TEXT,parent_node_id TEXT NOT NULL,
 provider TEXT NOT NULL,provider_thread_id TEXT,child_thread_id TEXT,origin TEXT NOT NULL,status TEXT NOT NULL,
 started_at TEXT,completed_at TEXT,updated_at TEXT NOT NULL,payload_json TEXT NOT NULL,
 completion_delivery_state TEXT);
CREATE INDEX orchestration_v2_projection_subagents_thread_idx
 ON orchestration_v2_projection_subagents(thread_id,started_at,subagent_id);
CREATE INDEX orchestration_v2_projection_subagents_settled_idx
 ON orchestration_v2_projection_subagents(thread_id,status,completion_delivery_state,run_id);
CREATE TABLE orchestration_v2_projection_turn_items(
 turn_item_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,run_id TEXT,node_id TEXT,provider_thread_id TEXT,
 provider_turn_id TEXT,parent_item_id TEXT,ordinal INTEGER NOT NULL,type TEXT NOT NULL,status TEXT NOT NULL,
 updated_at TEXT NOT NULL,payload_json TEXT NOT NULL);
CREATE INDEX orchestration_v2_projection_turn_items_thread_ordinal_idx
 ON orchestration_v2_projection_turn_items(thread_id,ordinal,turn_item_id);
BEGIN;
INSERT INTO projection_projects VALUES('p','Sample','C:\Work\sample','[]','2026-01-01','2026-01-01',NULL);
-- Threads 1 to 5 are at work. The rest finished long ago.
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2700)
INSERT INTO orchestration_v2_projection_threads
SELECT 'thread-'||i,'p','Sample thread '||i,'codex','full','default',NULL,'2026-01-01','2026-01-01',NULL,NULL,
 json_object('worktreePath','C:\Work\trees\sample\side-'||i,'lineage',json_object(),'filler',hex(zeroblob(650)))
FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<12000)
INSERT INTO orchestration_v2_projection_runs
SELECT 'run-'||i,'thread-'||(i%2700+1),i,'codex',NULL,CASE WHEN i>11995 THEN 'running' ELSE 'completed' END,
 CASE WHEN i>11995 THEN strftime('%Y-%m-%dT%H:%M:%fZ','now','-3 minutes') ELSE '2026-01-01T00:00:00.000Z' END,
 CASE WHEN i>11995 THEN NULL ELSE '2026-01-01T00:05:00.000Z' END,
 json_object('modelSelection',json_object('model','sample-model'),'filler',hex(zeroblob(620))),'codex'
FROM n;
UPDATE orchestration_v2_projection_runs SET thread_id='thread-'||(rowid-11995) WHERE rowid>11995;
UPDATE orchestration_v2_projection_runs SET provider_thread_id='provider-'||thread_id;
INSERT INTO orchestration_v2_projection_provider_threads
SELECT 'provider-'||thread_id,thread_id,'codex',
 json_object('nativeThreadRef',json_object('nativeId','native-'||thread_id))
FROM orchestration_v2_projection_threads;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2700)
INSERT INTO orchestration_v2_projection_subagents
SELECT 'sub-'||i,CASE WHEN i>2694 THEN 'thread-'||(i-2694) ELSE 'thread-'||i END,
 CASE WHEN i>2694 THEN 'run-'||(11995+min(i-2694,5)) ELSE 'run-'||(i-1) END,'node','codex',NULL,NULL,'provider_native',
 CASE WHEN i>2694 THEN 'running' ELSE 'completed' END,strftime('%Y-%m-%dT%H:%M:%fZ','now','-2 minutes'),
 CASE WHEN i>2694 THEN NULL ELSE '2026-01-01T00:05:00.000Z' END,'2026-01-01T00:05:00.000Z',
 json_object('title','Sample helper '||i,'model','small','filler',hex(zeroblob(2500+(i%7)*700))),NULL
FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<6000)
INSERT INTO orchestration_v2_projection_turn_items
SELECT 'item-'||i,'thread-'||(i%600+1),CASE WHEN i%600<5 THEN 'run-'||(11996+i%600) END,NULL,NULL,NULL,NULL,i,
 'command_execution','completed','2026-01-01T00:05:00.000Z',
 json_object('description','Run the sample','input','sample','output',hex(zeroblob(1500)))
FROM n;
COMMIT;
PRAGMA wal_checkpoint(TRUNCATE);
