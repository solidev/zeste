FROM "network_station" AS "t0"
LEFT JOIN "accounts_user" AS "manager" ON "manager"."id" = "t0"."manager_id"
WHERE ("manager"."username" = $1) IS NOT TRUE
-- params: [Text("sam")]
