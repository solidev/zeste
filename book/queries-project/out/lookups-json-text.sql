WHERE ("t0"."extra" ->> CAST($1 AS text)) = $2
-- params: [Text("colour"), Text("red")]
