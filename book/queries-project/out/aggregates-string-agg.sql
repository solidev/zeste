SELECT "t0"."region_id", string_agg("t0"."code", $1 ORDER BY "t0"."code"), ARRAY_AGG("t0"."city" ORDER BY "t0"."city")
FROM "network_station" AS "t0"
GROUP BY 1
ORDER BY 1
-- params: [Text(", ")]
