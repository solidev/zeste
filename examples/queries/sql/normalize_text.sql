CREATE FUNCTION normalize_text(text) RETURNS text
    LANGUAGE sql STABLE STRICT
    AS $$ SELECT btrim(regexp_replace(upper(unaccent($1)), '\s+', ' ', 'g')) $$;
