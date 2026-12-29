UPDATE "fleet_train" AS t0
SET "status" = u."status"
FROM unnest($1::bigint[], $2::character varying[]) AS u("id", "status")
WHERE t0."id" = u."id"
