SELECT (("t0"."code" || CAST($1 AS text)) || "t0"."name"), GREATEST("t0"."platforms", $2), NULLIF("t0"."city", $3)
FROM "network_station" AS "t0"
ORDER BY "t0"."id"
LIMIT 3
-- params: [Text(" – "), Int(10), Text("Paris")]
