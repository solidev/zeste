INSERT INTO "fleet_train" ("number", "name", "kind", "status", "depot_id")
SELECT u."number", u."name", u."kind", u."status", u."depot_id"
FROM unnest($1::character varying[], $2::character varying[], $3::character varying[], $4::character varying[], $5::bigint[]) WITH ORDINALITY AS u("number", "name", "kind", "status", "depot_id", "zeste_rank")
ORDER BY u."zeste_rank"
RETURNING "id", "number", "name", "kind", "status", "depot_id"
