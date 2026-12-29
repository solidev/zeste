SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "region"."name" AS "region__name", "region__parent"."name" AS "region__parent__name", (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."origin_id" = "t0"."id"), (SELECT COUNT(*) FROM "timetable_journey" AS "t1" WHERE "t1"."destination_id" = "t0"."id"), (SELECT COUNT(*) FROM "timetable_stop" AS "t1" WHERE "t1"."station_id" = "t0"."id")
FROM "network_station" AS "t0"
INNER JOIN "network_region" AS "region" ON "region"."id" = "t0"."region_id"
LEFT JOIN "network_region" AS "region__parent" ON "region__parent"."id" = "region"."parent_id"
ORDER BY "t0"."id"
LIMIT 2
-- params: []
