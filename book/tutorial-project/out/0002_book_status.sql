-- zeste migration: catalog 0002_book_status

-- add catalog_book.status
ALTER TABLE "catalog_book" ADD COLUMN "status" character varying(10) NOT NULL DEFAULT 'available';
