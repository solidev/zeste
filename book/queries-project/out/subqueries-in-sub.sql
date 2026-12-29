WHERE "t0"."id" IN (SELECT "t1"."origin_id" FROM "timetable_journey" AS "t1" WHERE "t1"."status" = $1)
-- params: [Text("planned")]
