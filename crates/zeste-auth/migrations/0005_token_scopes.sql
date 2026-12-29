-- zeste migration: zeste_auth 0005_token_scopes

-- add zeste_auth_api_token.last_used
ALTER TABLE "zeste_auth_api_token" ADD COLUMN "last_used" timestamp with time zone;

-- add zeste_auth_api_token.read_only
ALTER TABLE "zeste_auth_api_token" ADD COLUMN "read_only" boolean NOT NULL DEFAULT false;

-- add zeste_auth_api_token.paths
ALTER TABLE "zeste_auth_api_token" ADD COLUMN "paths" text[] NOT NULL DEFAULT '{}';
