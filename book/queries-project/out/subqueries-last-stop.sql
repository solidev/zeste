SELECT "t0"."id", (SELECT "t1"."station_id" FROM "timetable_stop" AS "t1" WHERE "t1"."journey_id" = "t0"."id" ORDER BY "t1"."rank" DESC LIMIT 1) AS "last_station"
FROM "timetable_journey" AS "t0"
ORDER BY "t0"."id"
-- params: []
