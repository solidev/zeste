SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
WHERE "t0"."opened" IS NOT NULL OR ("t0"."opened" IS NULL AND "t0"."name" > $1) OR ("t0"."opened" IS NULL AND "t0"."name" = $2 AND "t0"."id" > CAST($3 AS bigint))
ORDER BY "t0"."opened" DESC NULLS FIRST, "t0"."name", "t0"."id"
-- params: [Text("Brest"), Text("Brest"), Int(3)]
