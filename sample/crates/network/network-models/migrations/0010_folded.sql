-- zeste migration: network 0010_folded

-- create function folded(text)
CREATE FUNCTION folded(text) RETURNS text
    LANGUAGE sql STABLE STRICT
    AS $$ SELECT btrim(regexp_replace(upper(unaccent($1)), '\s+', ' ', 'g')) $$;
