SELECT COUNT(*)
FROM "network_station" AS "t0"
WHERE "t0"."status" = $1
-- params: [Text("open")]
