FROM "timetable_journey" AS "t0"
WHERE NOT EXISTS (SELECT 1 FROM "timetable_stop" AS "t1" WHERE "t1"."journey_id" = "t0"."id" AND TRUE)
-- params: []
