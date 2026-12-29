-- zeste migration: accounts 0003_user_email

-- add accounts_user.email
ALTER TABLE "accounts_user" ADD COLUMN "email" character varying(254);
