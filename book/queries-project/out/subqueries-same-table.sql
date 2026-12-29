WHERE "t0"."capacity" = (SELECT MAX("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."train_id")
-- params: []
