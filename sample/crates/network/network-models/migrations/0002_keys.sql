-- zeste migration: network 0002_keys
-- depends: accounts 0001_initial

-- key network_station.manager_id
ALTER TABLE "network_station" ADD CONSTRAINT "network_station_manager_id_fkey" FOREIGN KEY ("manager_id") REFERENCES "accounts_user" ("id") ON DELETE SET NULL;
CREATE INDEX "network_station_manager_id_idx" ON "network_station" ("manager_id");
