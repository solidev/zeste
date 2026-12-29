UPDATE "fleet_train" AS "t0"
SET "status" = $1
WHERE "t0"."id" = CAST($2 AS bigint)
-- params: [Text("retired"), Int(102)]
