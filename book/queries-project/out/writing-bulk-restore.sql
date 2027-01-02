INSERT INTO "fleet_train" ("id", "number", "name", "kind", "status", "depot_id")
SELECT u."id", u."number", u."name", u."kind", u."status", u."depot_id"
FROM unnest($1::bigint[], $2::character varying[], $3::character varying[], $4::character varying[], $5::character varying[], $6::bigint[]) WITH ORDINALITY AS u("id", "number", "name", "kind", "status", "depot_id", "zeste_rank")
ORDER BY u."zeste_rank"
ON CONFLICT ("id") DO UPDATE
SET "number" = EXCLUDED."number", "name" = EXCLUDED."name", "kind" = EXCLUDED."kind", "status" = EXCLUDED."status", "depot_id" = EXCLUDED."depot_id";

SELECT setval(seq, largest) FROM (SELECT pg_get_serial_sequence($1, $2) AS seq, (SELECT max("id") FROM "fleet_train") AS largest) AS s WHERE seq IS NOT NULL AND largest >= 1 AND largest > COALESCE(pg_sequence_last_value(CAST(seq AS regclass)), 0)
