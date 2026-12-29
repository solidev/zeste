FROM "network_station" AS "t0"
WHERE NOT ("t0"."opened" IS NULL) AND ("t0"."platforms" < CAST($1 AS bigint)) IS NOT TRUE
-- params: [Int(10)]
