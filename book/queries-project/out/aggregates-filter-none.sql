WHERE (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id" AND "t1"."status" = $1) = CAST($2 AS bigint)
-- params: [Text("planned"), Int(0)]
