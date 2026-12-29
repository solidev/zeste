SELECT "t0"."code", ("t0"."platforms" + $1), ("t0"."platforms" * $2), ("t0"."platforms" / $3), -("t0"."id")
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
LIMIT 3
-- params: [Int(1), Int(2), Int(3)]
