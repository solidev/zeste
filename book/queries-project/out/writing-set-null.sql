UPDATE "network_station" AS "t0"
SET "opened" = NULL
WHERE "t0"."id" = CAST($1 AS bigint)
-- params: [Int(6)]
