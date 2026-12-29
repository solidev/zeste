SELECT date_trunc('week', "t0"."departs_at", 'UTC'), COUNT(*)
FROM "timetable_journey" AS "t0"
GROUP BY 1
-- params: []
