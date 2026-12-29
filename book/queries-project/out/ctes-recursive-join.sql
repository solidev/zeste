WITH RECURSIVE "below"("id", "name", "depth") AS (SELECT "t0"."id", "t0"."name", CAST($1 AS bigint) FROM "network_region" AS "t0" WHERE "t0"."id" = CAST($2 AS bigint) UNION ALL SELECT "t0"."id", "t0"."name", ("below"."depth" + $3) FROM "network_region" AS "t0" INNER JOIN "below" ON "t0"."parent_id" = "below"."id")
SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
INNER JOIN "below" ON "t0"."region_id" = "below"."id"
WHERE "below"."depth" >= CAST($4 AS bigint)
ORDER BY "t0"."id"
-- params: [Int(0), Int(1), Int(1), Int(1)]
