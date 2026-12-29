SELECT "t0"."name", similarity("t0"."name", $1)
FROM "network_station" AS "t0"
WHERE similarity("t0"."name", $2) > $3
ORDER BY similarity("t0"."name", $4) DESC
-- params: [Text("Ren"), Text("Ren"), Float(0.2), Text("Ren")]
