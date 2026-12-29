-- zeste migration: accounts 0002_keys
-- depends: network 0001_initial

-- key accounts_user.home_station_id
ALTER TABLE "accounts_user" ADD CONSTRAINT "accounts_user_home_station_id_fkey" FOREIGN KEY ("home_station_id") REFERENCES "network_station" ("id") ON DELETE SET NULL;
CREATE INDEX "accounts_user_home_station_id_idx" ON "accounts_user" ("home_station_id");
