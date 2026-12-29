WITH RECURSIVE "region_tree"("start", "key", "depth", "level", "seen") AS (SELECT "t0"."id", "t0"."id", CAST(0 AS bigint), CAST(NULL AS bigint), ARRAY["t0"."id"] FROM "network_region" AS "t0" WHERE "t0"."id" IN (CAST($1 AS bigint)) UNION ALL SELECT "region_tree"."start", "t0"."id", ("region_tree"."depth" + 1), ("region_tree"."level" + 1), ("region_tree"."seen" || "t0"."id") FROM "network_region" AS "t0" INNER JOIN "region_tree" ON "t0"."parent_id" = "region_tree"."key" WHERE ("t0"."id" <> ALL("region_tree"."seen")))
SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
INNER JOIN "region_tree" ON "t0"."region_id" = "region_tree"."key"
-- params: [Int(2)]
