SELECT "t0"."name", CAST((SELECT SUM(CASE WHEN "t1"."kind" = $1 THEN "t1"."capacity" WHEN "t1"."kind" = $2 THEN ("t1"."capacity" / $3) ELSE CAST($4 AS integer) END) FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS bigint)
FROM "fleet_train" AS "t0"
ORDER BY "t0"."id"
-- params: [Text("seats"), Text("sleeper"), Int(2), Int(0)]
