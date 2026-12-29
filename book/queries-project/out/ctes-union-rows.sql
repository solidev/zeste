SELECT *
FROM ((SELECT "t0"."city" FROM "network_station" AS "t0") UNION (SELECT "t0"."name" FROM "network_region" AS "t0")) AS "united"
-- params: []
