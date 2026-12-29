SELECT "t0"."code", "region"."id" AS "region__id", "region"."name" AS "region__name", ("region__parent"."id" IS NOT NULL), "region__parent"."id" AS "region__parent__id", "region__parent"."name" AS "region__parent__name", (SELECT COUNT(*) FROM "network_station" AS "t1" WHERE "t1"."region_id" = "region"."id")
FROM "network_station" AS "t0"
INNER JOIN "network_region" AS "region" ON "region"."id" = "t0"."region_id"
LEFT JOIN "network_region" AS "region__parent" ON "region__parent"."id" = "region"."parent_id"
WHERE "t0"."code" IN ($1, $2)
ORDER BY "t0"."id"
-- params: [Text("PAR"), Text("BRE")]
