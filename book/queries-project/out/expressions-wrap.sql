SELECT "t0"."code", (CAST("t0"."platforms" AS text) || ' platforms')
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
LIMIT 2
-- params: []
