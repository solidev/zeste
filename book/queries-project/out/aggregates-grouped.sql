SELECT "t0"."id", COALESCE("wagons_g0"."v0", 0), CAST("wagons_g0"."v1" AS bigint)
FROM "fleet_train" AS "t0"
LEFT JOIN (SELECT "t0"."train_id" AS "k", COUNT(*) AS "v0", SUM("t0"."capacity") AS "v1" FROM "fleet_wagon" AS "t0" GROUP BY 1) AS "wagons_g0" ON "wagons_g0"."k" = "t0"."id"
WHERE COALESCE("wagons_g0"."v0", 0) >= CAST($1 AS bigint)
ORDER BY CAST("wagons_g0"."v1" AS bigint) DESC
-- params: [Int(2)]
