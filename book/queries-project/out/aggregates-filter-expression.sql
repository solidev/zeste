WHERE CAST((SELECT SUM("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS bigint) > ("t0"."id" * $1)
-- params: [Int(100)]
