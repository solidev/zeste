SELECT COUNT(*), CAST(SUM("t0"."capacity") AS bigint), CAST(AVG("t0"."capacity") AS double precision), MIN("t0"."capacity"), MAX("t0"."capacity")
FROM "fleet_wagon" AS "t0"
WHERE "t0"."kind" <> $1
-- params: [Text("freight")]
