-- zeste migration: accounts 0005_user_confirmed

-- add accounts_user.is_confirmed
ALTER TABLE "accounts_user" ADD COLUMN "is_confirmed" boolean NOT NULL DEFAULT true;
