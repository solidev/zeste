WHERE "t0"."name" % $1 AND similarity("t0"."name", $1) >= $2
-- params: [Text("Ren"), Float(0.20000000298023224)]
-- SET LOCAL pg_trgm.similarity_threshold = '0.20000000298023224'
