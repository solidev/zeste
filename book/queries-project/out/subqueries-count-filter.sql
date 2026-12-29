WHERE (SELECT COUNT(*) FROM "booking_reservation" AS "t1" WHERE "t1"."journey_id" = "t0"."id" AND "t1"."status" = $1) >= CAST($2 AS bigint)
-- params: [Text("booked"), Int(2)]
