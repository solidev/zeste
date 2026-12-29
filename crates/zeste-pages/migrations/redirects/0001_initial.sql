-- zeste migration: zeste_redirect 0001_initial

-- create zeste_redirect
CREATE TABLE "zeste_redirect" (
    "id" character varying(2048) PRIMARY KEY,
    "target" character varying(2048),
    "status" integer NOT NULL DEFAULT 301
);
