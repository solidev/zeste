FROM "timetable_journey" AS "t0"
WHERE EXISTS (SELECT 1 FROM "timetable_stop" AS "t1" INNER JOIN "network_station" AS "t1__station" ON "t1__station"."id" = "t1"."station_id" WHERE "t1"."journey_id" = "t0"."id" AND "t1__station"."city" = $1)
-- params: [Text("Rennes")]
