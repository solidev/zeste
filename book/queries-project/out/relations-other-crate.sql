FROM "network_station" AS "t0"
INNER JOIN "accounts_user" AS "manager" ON "manager"."id" = "t0"."manager_id"
WHERE "manager"."username" = $1
-- params: [Text("sam")]
