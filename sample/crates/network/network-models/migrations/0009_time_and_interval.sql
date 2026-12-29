-- zeste migration: network 0009_time_and_interval

-- add network_station.opens_at
ALTER TABLE "network_station" ADD COLUMN "opens_at" time without time zone;
