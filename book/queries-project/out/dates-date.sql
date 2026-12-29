SELECT "t0"."code", CAST(EXTRACT(YEAR FROM "t0"."opened") AS integer), CAST(date_trunc('year', "t0"."opened") AS date), "t0"."opens_at"
FROM "network_station" AS "t0"
WHERE "t0"."opened" IS NOT NULL
ORDER BY "t0"."id"
-- params: []
