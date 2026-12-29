-- zeste migration: network 0017_region_stats

-- create materialized view network_region_stats
CREATE MATERIALIZED VIEW "network_region_stats" AS
-- Each region's stations and platforms: a materialized view, refreshed by
-- a job every hour (sample/src/jobs.rs).
SELECT region_id,
       CAST(count(*) AS bigint) AS stations,
       CAST(sum(platforms) AS bigint) AS platforms
FROM network_station
GROUP BY region_id
WITH DATA;
CREATE UNIQUE INDEX "network_region_stats_unique" ON "network_region_stats" ("region_id");
