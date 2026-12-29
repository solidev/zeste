SELECT "t0"."code", ("t0"."arrives_at" - "t0"."departs_at"), (CAST(EXTRACT(EPOCH FROM ("t0"."arrives_at" - "t0"."departs_at")) AS double precision) / $1), ("t0"."arrives_at" + CAST($2 AS interval))
FROM "timetable_journey" AS "t0"
WHERE ("t0"."arrives_at" - "t0"."departs_at") > $3
ORDER BY "t0"."id"
-- params: [Float(3600.0), Interval(Interval(PT15M)), Interval(Interval(PT5H))]
