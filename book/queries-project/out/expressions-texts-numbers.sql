SELECT left(lower("t0"."name"), $1), length("t0"."name"), CAST(ROUND((CAST("t0"."platforms" AS double precision) / $2)) AS double precision), (("t0"."code" || CAST($3 AS text)) || CAST("t0"."platforms" AS text))
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
LIMIT 2
-- params: [Int(5), Float(3.0), Text("/")]
