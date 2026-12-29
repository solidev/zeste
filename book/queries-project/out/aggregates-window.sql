SELECT "t0"."name", rank() OVER (PARTITION BY "t0"."region_id" ORDER BY "t0"."platforms" DESC, "t0"."id"), CAST(SUM("t0"."platforms") OVER (PARTITION BY "t0"."region_id") AS bigint), lag("t0"."platforms", 1) OVER (PARTITION BY "t0"."region_id" ORDER BY "t0"."platforms" DESC, "t0"."id")
FROM "network_station" AS "t0"
ORDER BY "t0"."region_id", "t0"."platforms" DESC
-- params: []
