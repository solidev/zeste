-- zeste migration: network 0011_station_facilities

-- add network_station.facilities
ALTER TABLE "network_station" ADD COLUMN "facilities" jsonb NOT NULL DEFAULT '{}'::jsonb;
