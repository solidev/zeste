SELECT "t0"."journey_id", COUNT(*), COUNT(*) FILTER (WHERE "t0"."status" = $1)
FROM "booking_reservation" AS "t0"
GROUP BY 1
ORDER BY 1
-- params: [Text("booked")]
