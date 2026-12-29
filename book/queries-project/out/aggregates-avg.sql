SELECT "t0"."id", CAST((SELECT AVG("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS double precision), (SELECT MIN("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id"), CAST((SELECT STDDEV_POP("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS double precision), CAST((SELECT STDDEV_SAMP("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS double precision)
FROM "fleet_train" AS "t0"
ORDER BY "t0"."id"
-- params: []
