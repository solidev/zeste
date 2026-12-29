SELECT "t0"."username", COALESCE("groups_g0"."v0", 0)
FROM "accounts_user" AS "t0"
LEFT JOIN (SELECT "groups_through"."user_id" AS "k", COUNT(*) AS "v0" FROM "accounts_group" AS "t0" INNER JOIN "accounts_user_groups" AS "groups_through" ON "groups_through"."group_id" = "t0"."id" GROUP BY 1) AS "groups_g0" ON "groups_g0"."k" = "t0"."id"
ORDER BY "t0"."id"
-- params: []
