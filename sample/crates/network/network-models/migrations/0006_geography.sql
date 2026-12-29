-- zeste migration: network 0006_geography

-- extension postgis
CREATE EXTENSION IF NOT EXISTS "postgis";

-- add network_region.shape
ALTER TABLE "network_region" ADD COLUMN "shape" geography(MultiPolygon,4326);

-- add network_station.position
ALTER TABLE "network_station" ADD COLUMN "position" geography(Point,4326);
