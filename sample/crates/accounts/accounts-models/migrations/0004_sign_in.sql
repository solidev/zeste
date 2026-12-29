-- zeste migration: accounts 0004_sign_in

-- add accounts_user.password
ALTER TABLE "accounts_user" ADD COLUMN "password" character varying(128) NOT NULL DEFAULT '';

-- add accounts_user.last_login
ALTER TABLE "accounts_user" ADD COLUMN "last_login" timestamp with time zone;

-- add accounts_user.is_active
ALTER TABLE "accounts_user" ADD COLUMN "is_active" boolean NOT NULL DEFAULT true;
