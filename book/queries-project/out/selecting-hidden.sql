SELECT "t0"."region_id", "t0"."code", "t0"."name"
FROM "network_station" AS "t0"
WHERE "t0"."code" IN ($1, $2, $3)
ORDER BY "t0"."id"
-- params: [Text("PAR"), Text("BRE"), Text("LYO")]
