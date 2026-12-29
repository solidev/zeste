WHERE CAST(EXTRACT(MONTH FROM ("t0"."departs_at" AT TIME ZONE 'UTC')) AS integer) = CAST($1 AS bigint)
-- params: [Int(5)]
