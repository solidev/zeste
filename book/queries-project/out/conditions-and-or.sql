WHERE "t0"."status" = $1 AND ("t0"."city" = $2 OR "t0"."platforms" >= CAST($3 AS bigint))
-- params: [Text("open"), Text("Paris"), Int(10)]
