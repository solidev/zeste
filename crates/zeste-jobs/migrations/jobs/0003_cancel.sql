-- zeste migration: zeste_jobs 0003_cancel

-- add zeste_job_run.cancel_requested
ALTER TABLE "zeste_job_run" ADD COLUMN "cancel_requested" timestamp with time zone;

-- add zeste_job_run.timeout_secs
ALTER TABLE "zeste_job_run" ADD COLUMN "timeout_secs" double precision;
