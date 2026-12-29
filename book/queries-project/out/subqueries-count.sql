SELECT "t0"."code", (SELECT COUNT(*) FROM "booking_reservation" AS "t1" WHERE "t1"."journey_id" = "t0"."id" AND "t1"."status" = $1)
FROM "timetable_journey" AS "t0"
ORDER BY "t0"."id"
-- params: [Text("booked")]
