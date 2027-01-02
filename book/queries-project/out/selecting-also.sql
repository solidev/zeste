SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities", "region"."name" AS "region__name", (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id")
FROM "network_station" AS "t0"
INNER JOIN "network_region" AS "region" ON "region"."id" = "t0"."region_id"
WHERE "t0"."platforms" >= CAST($1 AS bigint)
ORDER BY "t0"."name"
LIMIT 3
-- params: [Int(2)]
