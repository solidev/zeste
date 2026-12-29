UPDATE "network_station" AS "t0"
SET "platforms" = CASE WHEN "t0"."platforms" < CAST($1 AS bigint) THEN CAST($2 AS integer) ELSE "t0"."platforms" END
WHERE "t0"."id" IN (SELECT "t1"."id" FROM "network_station" AS "t1" INNER JOIN "network_region" AS "t1__region" ON "t1__region"."id" = "t1"."region_id" WHERE "t1__region"."name" = $3)
-- params: [Int(8), Int(8), Text("Finistère")]
