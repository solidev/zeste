# Library

An API on [zeste](https://github.com/solidev/zeste).

```bash
cp -n .env.example .env       # the database, the address to listen on
docker compose up -d          # a PostgreSQL
zeste make                    # write the migrations of what changed in the models
zeste migrate                 # apply them
zeste serve                   # http://127.0.0.1:8080
```

`zeste help-app` lists the application's commands, `zeste --help` the tool's.

## Before a commit, and in the CI

zeste's promise is that an application which builds, and whose checks
pass, fails in production only for what the data decides. The checks are
your part of it:

```bash
cargo build                   # most mistakes stop here, with a sentence
zeste check                   # the models, the resources and the migrations hold together
cargo test                    # the same, and the migrations applied to an empty schema
```

`cargo test` needs the PostgreSQL of `.env` (`ZESTE_TEST_DATABASE_URL`):
without it the tests fail rather than pass without running;
`ZESTE_TEST_SKIP_DATABASE=1` skips them on purpose. With migrations whose
SQL is written by hand, add `zeste verify`, which applies every migration
to an empty schema.

Growing it:

```bash
zeste add domain fleet
zeste add model fleet Train number:i32 name:String
zeste add resource fleet Train
```
