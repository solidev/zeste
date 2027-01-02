-- zeste migration: library 0002_add_library_article_tables

-- add library_article.tables
ALTER TABLE "library_article" ADD COLUMN "tables" jsonb NOT NULL DEFAULT '{}'::jsonb;
