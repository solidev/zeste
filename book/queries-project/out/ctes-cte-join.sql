WITH "busy"("station") AS (SELECT "t0"."origin_id" FROM "timetable_journey" AS "t0")
SELECT "t0"."name", COUNT(*)
FROM "network_station" AS "t0"
INNER JOIN "busy" ON "t0"."id" = "busy"."station"
GROUP BY 1
ORDER BY 1
-- params: []
