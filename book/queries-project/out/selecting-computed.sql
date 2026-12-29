SELECT "t0"."id", (SELECT COUNT(*) FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id")
FROM "fleet_train" AS "t0"
ORDER BY "t0"."id"
-- params: []
