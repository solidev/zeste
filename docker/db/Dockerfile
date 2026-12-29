# The test database: PostgreSQL 18 with PostGIS, and pgvector for the
# feature `vector` (its tests are skipped on a server without it).
FROM postgis/postgis:18-3.6
RUN apt-get update \
 && apt-get install -y --no-install-recommends postgresql-18-pgvector \
 && rm -rf /var/lib/apt/lists/*
