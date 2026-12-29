WHERE "t0"."id" IN (SELECT "t1"."target_id" FROM "network_line_grant" AS "t1" WHERE "t1"."permission" IN ($1, $2) AND ("t1"."user_id" = CAST($3 AS bigint) OR "t1"."group_id" IN (CAST($4 AS bigint))))
-- params: [Text("MANAGE"), Text("EDIT"), Int(3), Int(2)]
