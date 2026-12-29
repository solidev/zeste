WHERE ("t0"."platforms" * $1) > CAST($2 AS bigint)
-- params: [Int(2), Int(30)]
