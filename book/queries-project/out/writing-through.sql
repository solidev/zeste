UPDATE "network_station" AS "t0"
SET "status" = $1
WHERE "t0"."id" IN (SELECT "t1"."id" FROM "network_station" AS "t1" INNER JOIN "network_region" AS "t1__region" ON "t1__region"."id" = "t1"."region_id" WHERE "t1__region"."name" = $2)
-- params: [Text("open"), Text("Finistère")]
