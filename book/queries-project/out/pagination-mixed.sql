SELECT "t0"."id", "t0"."code", "t0"."name", "t0"."city", "t0"."status", "t0"."platforms", "t0"."services", "t0"."opened", "t0"."region_id", "t0"."manager_id", "t0"."photo", "t0"."position", "t0"."opens_at", "t0"."facilities"
FROM "network_station" AS "t0"
WHERE "t0"."platforms" <= CAST($1 AS bigint) AND ("t0"."platforms" < CAST($2 AS bigint) OR ("t0"."platforms" = CAST($3 AS bigint) AND "t0"."name" > $4) OR ("t0"."platforms" = CAST($5 AS bigint) AND "t0"."name" = $6 AND "t0"."id" > CAST($7 AS bigint)))
ORDER BY "t0"."platforms" DESC, "t0"."name", "t0"."id"
LIMIT 3
-- params: [Int(13), Int(13), Int(13), Text("Toulouse Matabiau"), Int(13), Text("Toulouse Matabiau"), Int(5)]
