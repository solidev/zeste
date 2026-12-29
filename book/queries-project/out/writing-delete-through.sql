DELETE FROM "network_region" AS "t0"
WHERE "t0"."id" IN (SELECT "t1"."id" FROM "network_region" AS "t1" INNER JOIN "network_region" AS "t1__parent" ON "t1__parent"."id" = "t1"."parent_id" WHERE "t1__parent"."name" = $1)
-- params: [Text("Nowhere")]
