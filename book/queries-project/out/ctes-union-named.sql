SELECT *
FROM ((SELECT "t0"."name", CAST($1 AS text) FROM "network_station" AS "t0") UNION ALL (SELECT "t0"."name", CAST($2 AS text) FROM "network_region" AS "t0")) AS "united"("name", "kind")
WHERE "united"."name" LIKE $3
ORDER BY "united"."kind", "united"."name"
-- params: [Text("station"), Text("region"), Text("B%")]
