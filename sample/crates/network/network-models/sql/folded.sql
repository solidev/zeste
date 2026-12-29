CREATE FUNCTION folded(text) RETURNS text
    LANGUAGE sql STABLE STRICT
    AS $$ SELECT btrim(regexp_replace(upper(unaccent($1)), '\s+', ' ', 'g')) $$;
