SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM ((SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities" FROM "network_station" AS "t0" WHERE "t0"."city" = $1) UNION (SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities" FROM "network_station" AS "t0" WHERE "t0"."platforms" >= CAST($2 AS bigint))) AS "t0"
INNER JOIN "network_region" AS "region" ON "region"."id" = "t0"."region_id"
WHERE "region"."name" = $3
ORDER BY "t0"."id"
LIMIT 5
-- params: [Text("Paris"), Int(20), Text("Italia")]
