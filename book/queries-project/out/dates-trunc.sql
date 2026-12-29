SELECT date_trunc('month', "t0"."departs_at", 'UTC'), COUNT(*)
FROM "timetable_journey" AS "t0"
GROUP BY 1
ORDER BY 1
-- params: []
