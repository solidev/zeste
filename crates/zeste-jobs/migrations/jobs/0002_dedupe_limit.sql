-- zeste migration: zeste_jobs 0002_dedupe_limit

-- add zeste_job_run.dedupe_key
ALTER TABLE "zeste_job_run" ADD COLUMN "dedupe_key" character varying(300);

-- add zeste_job_run.limit_key
ALTER TABLE "zeste_job_run" ADD COLUMN "limit_key" character varying(200);

-- add zeste_job_run.limit_max
ALTER TABLE "zeste_job_run" ADD COLUMN "limit_max" integer;

-- unique index zeste_job_run (dedupe_key) where state = 'queued'
CREATE UNIQUE INDEX "zeste_job_run_dedupe_queued_idx" ON "zeste_job_run" ("dedupe_key") WHERE state = 'queued';

-- index zeste_job_run zeste_job_run_limit_running_idx
CREATE INDEX "zeste_job_run_limit_running_idx" ON "zeste_job_run" (limit_key) WHERE state = 'running';
