INSERT INTO "fleet_train" ("number", "name", "kind", "status", "depot_id")
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT ("number") DO UPDATE
SET "name" = $6
RETURNING (xmax = 0), "id", "number", "name", "kind", "status", "depot_id"
