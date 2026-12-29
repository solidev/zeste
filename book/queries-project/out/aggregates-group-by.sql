SELECT "t0"."journey_id", COUNT(*)
FROM "booking_reservation" AS "t0"
WHERE "t0"."status" = $1
GROUP BY 1
HAVING COUNT(*) >= CAST($2 AS bigint)
-- params: [Text("booked"), Int(2)]
