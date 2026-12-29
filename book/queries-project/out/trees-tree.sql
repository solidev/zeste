WITH RECURSIVE "region_tree"("tree_depth", "tree_path", "tree_ordering", "tree_pk") AS (SELECT CAST(0 AS bigint), ARRAY["t0"."id"], ARRAY[CAST("t0"."name" AS text)], "t0"."id" FROM "network_region" AS "t0" WHERE "t0"."parent_id" IS NULL UNION ALL SELECT ("region_tree"."tree_depth" + 1), ("region_tree"."tree_path" || "t0"."id"), ("region_tree"."tree_ordering" || CAST("t0"."name" AS text)), "t0"."id" FROM "network_region" AS "t0" INNER JOIN "region_tree" ON "t0"."parent_id" = "region_tree"."tree_pk")
SELECT "t0"."id", "region_tree"."tree_depth", "region_tree"."tree_path"
FROM "network_region" AS "t0"
INNER JOIN "region_tree" ON "t0"."id" = "region_tree"."tree_pk"
ORDER BY "region_tree"."tree_ordering"
-- params: []
