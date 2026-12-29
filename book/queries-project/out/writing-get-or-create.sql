SELECT "t0"."id", "t0"."number", "t0"."name", "t0"."kind", "t0"."status", "t0"."depot_id"
FROM "fleet_train" AS "t0"
WHERE "t0"."number" = $1
ORDER BY "t0"."id"
LIMIT 1;

INSERT INTO "fleet_train" ("number", "name", "kind", "status", "depot_id")
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT ("number") DO NOTHING
RETURNING "id", "number", "name", "kind", "status", "depot_id"
