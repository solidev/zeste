FROM "timetable_journey" AS "t0"
LEFT JOIN "fleet_driver" AS "driver" ON "driver"."id" = "t0"."driver_id"
WHERE "driver"."name" = $1 OR "t0"."status" = $2
-- params: [Text("Dana Driver"), Text("cancelled")]
