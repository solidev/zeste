-- zeste migration: network 0016_spatial_indexes

-- index network_region network_region_shape_idx
CREATE INDEX "network_region_shape_idx" ON "network_region" USING gist ("shape");

-- index network_station network_station_position_idx
CREATE INDEX "network_station_position_idx" ON "network_station" USING gist ("position");
