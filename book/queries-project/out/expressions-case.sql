SELECT "t0"."id", "t0"."kind", CASE WHEN "t0"."kind" = $1 THEN "t0"."capacity" WHEN "t0"."kind" = $2 THEN ("t0"."capacity" / $3) ELSE CAST($4 AS integer) END
FROM "fleet_wagon" AS "t0"
ORDER BY CASE WHEN "t0"."kind" = $5 THEN "t0"."capacity" WHEN "t0"."kind" = $6 THEN ("t0"."capacity" / $7) ELSE CAST($8 AS integer) END DESC, "t0"."id"
-- params: [Text("seats"), Text("sleeper"), Int(2), Int(0), Text("seats"), Text("sleeper"), Int(2), Int(0)]
