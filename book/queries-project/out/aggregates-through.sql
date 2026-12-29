SELECT "t0"."code", (SELECT COUNT(*) FROM "fleet_wagon" AS "t1" WHERE "t1"."train_id" = "train"."id")
FROM "timetable_journey" AS "t0"
INNER JOIN "fleet_train" AS "train" ON "train"."id" = "t0"."train_id"
ORDER BY "t0"."id"
-- params: []
