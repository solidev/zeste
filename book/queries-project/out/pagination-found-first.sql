WITH "found" AS MATERIALIZED (SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities" FROM "network_station" AS "t0" WHERE "t0"."region_id" = CAST($1 AS bigint))
SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "found" AS "t0"
ORDER BY "t0"."id"
LIMIT 2
-- params: [Int(1)]
