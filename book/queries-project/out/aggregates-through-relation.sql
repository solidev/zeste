SELECT "wagon"."train_id" AS "wagon__train_id", COUNT(*)
FROM "booking_reservation" AS "t0"
INNER JOIN "fleet_wagon" AS "wagon" ON "wagon"."id" = "t0"."wagon_id"
GROUP BY 1
ORDER BY 2 DESC
-- params: []
