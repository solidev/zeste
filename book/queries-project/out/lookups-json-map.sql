WHERE CAST(("t0"."stats" -> 'gammes' ->> CAST($1 AS text)) AS bigint) >= CAST($2 AS bigint)
-- params: [Text("1G"), Int(1000)]
