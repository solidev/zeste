FROM "timetable_journey" AS "t0"
INNER JOIN "fleet_driver" AS "driver" ON "driver"."id" = "t0"."driver_id"
WHERE "driver"."name" = $1
-- params: [Text("Dana Driver")]
