-- zeste migration: fleet 0003_driver_grade

-- create type driver_grade
CREATE TYPE "driver_grade" AS ENUM ('trainee', 'driver', 'instructor');

-- add fleet_driver.grade
ALTER TABLE "fleet_driver" ADD COLUMN "grade" driver_grade NOT NULL DEFAULT 'trainee';
