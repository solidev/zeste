FROM "timetable_journey" AS "t0"
WHERE EXISTS (SELECT 1 FROM "timetable_stop" AS "t1" WHERE "t1"."journey_id" = "t0"."id" AND "t1"."station_id" = CAST($1 AS bigint)) AND EXISTS (SELECT 1 FROM "timetable_stop" AS "t1" WHERE "t1"."journey_id" = "t0"."id" AND "t1"."rank" = CAST($2 AS bigint))
-- params: [Int(2), Int(1)]
