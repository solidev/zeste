SELECT "t0"."code", COALESCE("t0"."opened", $1)
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
-- params: [Date(2000-01-01)]
