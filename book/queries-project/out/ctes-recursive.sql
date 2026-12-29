WITH RECURSIVE "below"("id", "name", "depth") AS (SELECT "t0"."id", "t0"."name", CAST($1 AS bigint) FROM "network_region" AS "t0" WHERE "t0"."id" = CAST($2 AS bigint) UNION ALL SELECT "t0"."id", "t0"."name", ("below"."depth" + $3) FROM "network_region" AS "t0" INNER JOIN "below" ON "t0"."parent_id" = "below"."id")
SELECT "below"."id", "below"."name", "below"."depth"
FROM "below"
-- params: [Int(0), Int(1), Int(1)]
