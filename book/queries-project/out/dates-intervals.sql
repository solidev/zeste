SELECT CAST(SUM("t0"."dwell") AS interval), CAST(AVG("t0"."dwell") AS interval), MAX("t0"."dwell")
FROM "timetable_stop" AS "t0"
-- params: []
