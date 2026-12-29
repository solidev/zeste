SELECT "t0"."journey_id", "t0"."status", COUNT(*)
FROM "booking_reservation" AS "t0"
GROUP BY 1, 2
ORDER BY 1, 2
-- params: []
