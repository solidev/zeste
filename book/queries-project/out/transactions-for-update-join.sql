FROM "booking_reservation" AS "t0"
INNER JOIN "timetable_journey" AS "journey" ON "journey"."id" = "t0"."journey_id"
WHERE "journey"."code" = $1
FOR UPDATE OF "t0"
-- params: [Text("J100")]
