WHERE NOT EXISTS (SELECT 1 FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id")
-- params: []
