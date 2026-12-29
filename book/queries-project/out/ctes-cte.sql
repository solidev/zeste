WITH "busy"("station") AS (SELECT "t0"."origin_id" FROM "timetable_journey" AS "t0")
SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
WHERE "t0"."id" IN (SELECT "busy"."station" FROM "busy")
ORDER BY "t0"."id"
-- params: []
