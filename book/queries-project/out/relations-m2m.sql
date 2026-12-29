FROM "accounts_user" AS "t0"
WHERE EXISTS (SELECT 1 FROM "accounts_group" AS "t1" INNER JOIN "accounts_user_groups" AS "groups_through" ON "groups_through"."group_id" = "t1"."id" WHERE "groups_through"."user_id" = "t0"."id" AND "t1"."slug" = $1)
-- params: [Text("drivers")]
