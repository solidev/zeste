SELECT CAST($1 AS bigint), CAST($2 AS text), NOW()
FROM "network_station" AS "t0"
LIMIT 1
-- params: [Int(5), Text("a")]
