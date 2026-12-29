SELECT "t0"."code", "origin"."city" AS "origin__city", "destination__region"."name" AS "destination__region__name"
FROM "timetable_journey" AS "t0"
INNER JOIN "network_station" AS "destination" ON "destination"."id" = "t0"."destination_id"
INNER JOIN "network_region" AS "destination__region" ON "destination__region"."id" = "destination"."region_id"
INNER JOIN "network_station" AS "origin" ON "origin"."id" = "t0"."origin_id"
ORDER BY "t0"."id"
-- params: []
