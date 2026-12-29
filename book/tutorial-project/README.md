# The tutorial's project

The library of the book's tutorial (`book/src/tutorial/`), kept so that
every command and every answer the tutorial shows can be run again.

- `replay.sh` builds the project from `zeste new`, part after part, and
  writes what each command printed in `out/`. Run it after a change of
  zeste; `git diff out/` then says which page of the tutorial to read again.
- `steps/` holds what a reader writes by hand, laid over the project at
  each part, in order.
- `out/generated/` holds what the `zeste` tool wrote, before a step
  replaced it.
- `library/` is the project as it is at the end of the tutorial.

The replay uses the PostgreSQL server of zeste's `docker-compose.yml`
(`make db`), on which it drops and creates a database `library`, and it
serves on port 8080. The dates, the tokens and the times in `out/` change
at each run; nothing else should.
