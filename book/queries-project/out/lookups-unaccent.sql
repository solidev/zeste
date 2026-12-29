WHERE upper(unaccent("t0"."city")) LIKE upper($1)
-- params: [Text("%quimper%")]
