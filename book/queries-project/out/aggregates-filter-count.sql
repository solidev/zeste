WHERE (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id") >= CAST($1 AS bigint)
-- params: [Int(2)]
