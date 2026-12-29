FROM "timetable_journey" AS "t0"
INNER JOIN "network_station" AS "origin" ON "origin"."id" = "t0"."origin_id"
INNER JOIN "accounts_user" AS "origin__manager" ON "origin__manager"."id" = "origin"."manager_id"
WHERE "origin__manager"."username" = $1
-- params: [Text("sam")]
