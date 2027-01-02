FROM "timetable_journey" AS "t0"
WHERE EXISTS (SELECT 1 FROM "timetable_stop" AS "t1" INNER JOIN "network_station" AS "t1__station" ON "t1__station"."id" = "t1"."station_id" INNER JOIN "network_region" AS "t1__station__region" ON "t1__station__region"."id" = "t1__station"."region_id" WHERE "t1"."journey_id" = "t0"."id" AND ("t1__station"."platforms" >= CAST($1 AS bigint) AND "t1__station__region"."restricted" = $2))
-- params: [Int(8), Bool(false)]
