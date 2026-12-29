FROM "timetable_journey" AS "t0"
INNER JOIN "network_station" AS "destination" ON "destination"."id" = "t0"."destination_id"
INNER JOIN "network_region" AS "destination__region" ON "destination__region"."id" = "destination"."region_id"
INNER JOIN "network_station" AS "origin" ON "origin"."id" = "t0"."origin_id"
WHERE "origin"."city" = $1 AND "origin"."code" = $2 AND "destination__region"."name" = $3
-- params: [Text("Paris"), Text("PAR"), Text("Finistère")]
