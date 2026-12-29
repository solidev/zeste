INSERT INTO "fleet_train" ("number", "name", "kind", "depot_id")
VALUES ($1, $2, $3, $4)
RETURNING "id", "number", "name", "kind", "status", "depot_id"
-- params: [Text("TGV1"), Text("Le Mistral"), Text("passenger"), Int(1)]
