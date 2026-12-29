SELECT COUNT(*)
FROM (SELECT 1 FROM "booking_reservation" AS "t0" WHERE "t0"."status" = $1 GROUP BY "t0"."journey_id" HAVING COUNT(*) >= CAST($2 AS bigint)) AS "counted"
-- params: [Text("booked"), Int(2)]
