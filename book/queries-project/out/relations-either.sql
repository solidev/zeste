FROM "network_station" AS "t0"
INNER JOIN "network_region" AS "region" ON "region"."id" = "t0"."region_id"
WHERE "t0"."platforms" >= CAST($1 AS bigint) AND "region"."restricted" = $2
-- params: [Int(8), Bool(false)]
