-- zeste migration: lab 0002_user_confirmed

-- add lab_user.is_confirmed
ALTER TABLE "lab_user" ADD COLUMN "is_confirmed" boolean NOT NULL DEFAULT true;
