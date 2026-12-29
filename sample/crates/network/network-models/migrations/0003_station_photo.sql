-- zeste migration: network 0003_station_photo

-- add network_station.photo
ALTER TABLE "network_station" ADD COLUMN "photo" character varying(500);
