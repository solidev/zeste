FROM "timetable_journey" AS "t0"
INNER JOIN "network_station" AS "origin" ON "origin"."id" = "t0"."origin_id"
WHERE "origin"."city" = $1
-- params: [Text("Paris")]
