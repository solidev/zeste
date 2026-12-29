SELECT "t0"."id", CAST($1 AS bigint)
FROM "network_station" AS "t0"
WHERE (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id") >= CAST($2 AS bigint)
ORDER BY "t0"."id"
-- params: [Int(10), Int(1)]
