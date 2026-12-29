SELECT "t0"."id", "t0"."code", "t0"."status", "t0"."journey_id", "t0"."wagon_id", "t0"."passenger_id", "t0"."goods_id", "t0"."seat", "t0"."booked_by_id", "t0"."created", "t0"."signature"
FROM "booking_reservation" AS "t0"
WHERE "t0"."status" = $1
ORDER BY "t0"."id"
LIMIT 1
FOR UPDATE OF "t0" SKIP LOCKED
-- params: [Text("booked")]
