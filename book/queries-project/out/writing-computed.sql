UPDATE "network_station" AS "t0"
SET "platforms" = ("t0"."platforms" + $1)
WHERE "t0"."city" = $2
-- params: [Int(1), Text("Paris")]
