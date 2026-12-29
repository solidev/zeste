SELECT "journey"."code" AS "journey__code", COUNT(*), ARRAY_AGG("t0"."wagon_id" ORDER BY "t0"."wagon_id")
FROM "booking_reservation" AS "t0"
INNER JOIN "timetable_journey" AS "journey" ON "journey"."id" = "t0"."journey_id"
GROUP BY 1
ORDER BY 1
-- params: []
