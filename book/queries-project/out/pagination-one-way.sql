SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
WHERE ROW("t0"."name", "t0"."id") > ROW($1, $2)
ORDER BY "t0"."name", "t0"."id"
LIMIT 3
-- params: [Text("Brest"), Int(3)]
