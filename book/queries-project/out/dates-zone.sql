SELECT "t0"."code", CAST(("t0"."departs_at" AT TIME ZONE 'Europe/Paris') AS date), CAST((EXTRACT(DOW FROM ("t0"."departs_at" AT TIME ZONE 'Europe/Paris')) + 1) AS integer)
FROM "timetable_journey" AS "t0"
WHERE CAST(EXTRACT(HOUR FROM ("t0"."departs_at" AT TIME ZONE 'Europe/Paris')) AS integer) < CAST($1 AS bigint)
-- params: [Int(6)]
