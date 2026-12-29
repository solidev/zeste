SELECT "t0"."id", (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id"), (SELECT COUNT(*) FROM "timetable_stop" AS "t1" WHERE "t1"."station_id" = "t0"."id")
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
-- params: []
