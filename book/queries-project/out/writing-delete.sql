DELETE FROM "fleet_train" AS "t0"
WHERE "t0"."number" IN ($1, $2)
-- params: [Text("TGV1"), Text("TGV2")]
