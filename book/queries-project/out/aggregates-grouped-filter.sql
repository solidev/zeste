SELECT "t0"."id", COALESCE("wagons_g0"."v0", 0)
FROM "fleet_train" AS "t0"
LEFT JOIN (SELECT "t0"."train_id" AS "k", COUNT(*) AS "v0" FROM "fleet_wagon" AS "t0" WHERE "t0"."kind" = $1 GROUP BY 1) AS "wagons_g0" ON "wagons_g0"."k" = "t0"."id"
ORDER BY "t0"."id"
-- params: [Text("seats")]
