FROM "timetable_journey" AS "t0"
INNER JOIN "network_station" AS "origin" ON "origin"."id" = "t0"."origin_id"
INNER JOIN "network_region" AS "origin__region" ON "origin__region"."id" = "origin"."region_id"
WHERE "origin"."platforms" >= CAST($1 AS bigint) AND "origin__region"."restricted" = $2
-- params: [Int(8), Bool(false)]
