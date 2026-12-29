SELECT "t0"."id", "t0"."code", "t0"."status", "t0"."train_id", "t0"."driver_id", "t0"."origin_id", "t0"."destination_id", "t0"."departs_at", "t0"."arrives_at", "t0"."id" AS "__zeste_chunk_key"
FROM "timetable_journey" AS "t0"
WHERE "t0"."status" <> $1 AND "t0"."id" > CAST($2 AS bigint)
ORDER BY "t0"."id"
LIMIT 2
-- params: [Text("cancelled"), Int(2)]
