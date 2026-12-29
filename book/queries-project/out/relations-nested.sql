FROM "network_station" AS "t0"
WHERE EXISTS (SELECT 1 FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id" AND EXISTS (SELECT 1 FROM "timetable_stop" AS "t2" WHERE "t2"."journey_id" = "t1"."id" AND "t2"."station_id" = CAST($1 AS bigint)))
-- params: [Int(2)]
