-- Each region's stations and platforms: a materialized view, refreshed by
-- a job every hour (sample/src/jobs.rs).
SELECT region_id,
       CAST(count(*) AS bigint) AS stations,
       CAST(sum(platforms) AS bigint) AS platforms
FROM network_station
GROUP BY region_id
