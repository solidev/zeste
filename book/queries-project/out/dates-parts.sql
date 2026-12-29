SELECT "t0"."code", CAST(EXTRACT(DAY FROM ("t0"."departs_at" AT TIME ZONE 'UTC')) AS integer), CAST(EXTRACT(HOUR FROM ("t0"."departs_at" AT TIME ZONE 'UTC')) AS integer)
FROM "timetable_journey" AS "t0"
WHERE CAST(EXTRACT(YEAR FROM ("t0"."departs_at" AT TIME ZONE 'UTC')) AS integer) = CAST($1 AS bigint) AND CAST(EXTRACT(MONTH FROM ("t0"."departs_at" AT TIME ZONE 'UTC')) AS integer) >= CAST($2 AS bigint)
ORDER BY "t0"."id"
-- params: [Int(2030), Int(5)]
