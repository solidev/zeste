-- zeste migration: auth 0002_user_confirmed

-- add auth_user.is_confirmed
ALTER TABLE "auth_user" ADD COLUMN "is_confirmed" boolean NOT NULL DEFAULT true;
