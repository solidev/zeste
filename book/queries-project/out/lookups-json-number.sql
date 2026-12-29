WHERE COALESCE(CAST(("t0"."stats" ->> 'billitems_6m') AS bigint), 0) > CAST($1 AS bigint)
-- params: [Int(100)]
