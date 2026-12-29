SELECT "t0"."code", CASE WHEN "t0"."opened" IS NULL THEN CAST($1 AS text) ELSE CAST($2 AS text) END, CASE WHEN "t0"."opened" IS NOT NULL THEN "t0"."opened" END
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
LIMIT 3
-- params: [Text("planned"), Text("open")]
