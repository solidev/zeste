SELECT "t0"."id", row_number() OVER (ORDER BY "t0"."id"), CAST(SUM("t0"."platforms") OVER (ORDER BY "t0"."id") AS bigint)
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
-- params: []
