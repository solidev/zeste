WHERE "t0"."stats" @> $1 OR "t0"."stats" @> $2
-- params: [Json(Object {"products": Array [Number(1)]}), Json(Object {"products": Array [Number(2)]})]
