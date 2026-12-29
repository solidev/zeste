SELECT "t0"."id", (SELECT COUNT(*) FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id"), CAST((SELECT SUM("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id") AS bigint), (SELECT COUNT(*) FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id" AND "t1"."kind" <> $1), (SELECT MAX("t1"."capacity") FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "t0"."id" AND "t1"."kind" <> $2)
FROM "fleet_train" AS "t0"
ORDER BY "t0"."id"
-- params: [Text("freight"), Text("freight")]
