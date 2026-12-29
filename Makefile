# zeste: the usual commands. `make help` lists them.
#
# The tests on PostgreSQL need the database of docker-compose.yml
# (`make db`), or any server at ZESTE_TEST_DATABASE_URL; without it they
# fail (`make test-nodb` skips them on purpose). pg_isready and psql wait
# for it and seed it.

CARGO ?= cargo
MDBOOK ?= mdbook
BOOK_HOST ?= 127.0.0.1
BOOK_PORT ?= 3000
export ZESTE_TEST_DATABASE_URL ?= postgres://zeste:zeste@127.0.0.1:54329/zeste_sample
# How long `db-wait` waits for the database, in seconds.
DB_WAIT ?= 30
# The plugins' servers, from docker-compose.yml: the cache's Redis and an S3
# server for the storage. Their tests are skipped when these are empty.
export ZESTE_TEST_REDIS_URL ?= redis://127.0.0.1:56379
export ZESTE_TEST_S3_URL ?= http://127.0.0.1:59000
# Mailpit, for the mail's SMTP tests: its SMTP server and its API.
export ZESTE_TEST_SMTP_URL ?= smtp://127.0.0.1:51025
export ZESTE_TEST_MAILPIT_URL ?= http://127.0.0.1:58025
# The sample's own database: the test one, by default.
DATABASE_URL ?= $(ZESTE_TEST_DATABASE_URL)
BIND ?= 127.0.0.1:8080
# The projects of examples/.
EXAMPLES = hello api queries site services
# The tests: the workspace with every feature on, then each example with the
# features it asks for (an application's `check` wants the extensions of
# those that are on, `trigram`'s among them).
TEST_WORKSPACE = $(CARGO) test --workspace --all-features $(EXAMPLES:%=--exclude %)
TEST_EXAMPLES = for example in $(EXAMPLES); do $(CARGO) test -p $$example || exit 1; done
SAMPLE = $(CARGO) run -q -p sample --

.DEFAULT_GOAL := help
.PHONY: help build release check fmt fmt-check clippy doc test test-e2e test-nodb lint ci openapi-ts \
        test-examples size size-check agents-check docs-check docs-write rebuild-time db db-down db-wait s3-bucket book book-api book-serve book-clean d2-check \
        sample sample-check sample-migrate sample-status sample-seed sample-openapi \
        sample-serve sample-serve-axum install-cli clean

help: ## this list
	@grep -hE '^[a-zA-Z0-9_-]+:.*## ' $(MAKEFILE_LIST) | \
	  awk 'BEGIN {FS = ":.*## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# --- compiling ---------------------------------------------------------

build: ## build the workspace, every feature
	$(CARGO) build --workspace --all-features

release: ## build the workspace in release mode
	$(CARGO) build --workspace --all-features --release

check: ## type-check the workspace, every feature
	$(CARGO) check --workspace --all-targets --all-features

fmt: ## format the code
	$(CARGO) fmt --all

fmt-check: ## fail if the code is not formatted
	$(CARGO) fmt --all -- --check

clippy: ## clippy on the feature sets, warnings as errors
	$(CARGO) clippy --workspace --all-targets --all-features -- -D warnings
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(CARGO) clippy --workspace --all-targets --no-default-features -- -D warnings
	# zeste alone, without what the sample turns on (`nested-routes`,
	# `i18n`): the workspace's sets above have it, the code without it is
	# checked here (the pages of a site in one language among it).
	$(CARGO) clippy -p zeste-core -p zeste-api -p zeste-macros -p zeste-pages -p zeste-cache --lib --features zeste-core/axum,zeste-core/actix,zeste-pages/cache -- -D warnings

doc: ## the API documentation, warnings as errors
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --all-features --no-deps

test: db-wait ## every test, on PostgreSQL
	$(TEST_WORKSPACE)
	$(TEST_EXAMPLES)

test-e2e: db-wait ## projects made by `zeste new` and `zeste inspect`, built, checked (slow)
	ZESTE_CLI_E2E=1 $(CARGO) test -p zeste-cli --test project --test inspect

test-nodb: ## the tests that need no database
	env -u ZESTE_TEST_DATABASE_URL -u ZESTE_TEST_REDIS_URL -u ZESTE_TEST_S3_URL -u ZESTE_TEST_SMTP_URL -u ZESTE_TEST_MAILPIT_URL ZESTE_TEST_SKIP_DATABASE=1 sh -c '$(TEST_WORKSPACE) && $(TEST_EXAMPLES)'

test-examples: db-wait ## the projects of examples/, on PostgreSQL
	$(TEST_EXAMPLES)

lint: fmt-check clippy doc sample-check size-check agents-check docs-check ## what to run before a commit

ci: lint test book ## lint, every test, the book (its links to the API checked)

# --- the code's shape (tools/code-size) -----------------------------------

size: ## files over 250/500 lines of code, functions over 50/80, per crate (CRATE=zeste-db; ARGS=--undoc)
	@$(CARGO) run -q -p code-size -- $(ARGS) $(CRATE)

size-check: ## fail on a file or function over its ceiling, outside tools/code-size/allow.txt
	@$(CARGO) run -q -p code-size -- --check

agents-check: ## book/agents/AGENTS.md: its snippets still the code they quote, its paths there, short
	@$(CARGO) run -q -p book-llms -- check

docs-check: ## the API documentation's examples: still the lines of the projects they are copied from
	@$(CARGO) run -q -p doc-examples

docs-write: ## copy them again from the projects
	@$(CARGO) run -q -p doc-examples -- --write

rebuild-time: ## the sample's debug rebuild after a change to one file, touched and edited (FILES=…)
	tools/rebuild-time.sh both $(FILES)

install-cli: ## install the `zeste` tool from this checkout, and `zeste add pages`
	$(CARGO) install --path crates/zeste-cli
	$(CARGO) install --path crates/zeste-pages-cli

clean: book-clean ## remove what was built
	$(CARGO) clean

# --- the test database -------------------------------------------------

db: ## start the servers of docker-compose.yml: PostgreSQL (54329), Redis (56379), S3 (59000), Mailpit (51025, 58025)
	docker compose up -d
	@$(MAKE) -s db-wait
	@$(MAKE) -s s3-bucket

s3-bucket: # the bucket the storage tests write in (zeste-test); fails when it cannot be made
	@for i in $$(seq 1 $(DB_WAIT)); do \
	  code=$$(curl -s -o /dev/null -w '%{http_code}' --aws-sigv4 "aws:amz:us-east-1:s3" \
	    -H "x-amz-content-sha256: UNSIGNED-PAYLOAD" \
	    --user zeste:zestezeste -X PUT "$(ZESTE_TEST_S3_URL)/zeste-test"); \
	  case "$$code" in \
	    200|409) exit 0 ;; \
	    000) sleep 1 ;; \
	    *) echo "S3 at $(ZESTE_TEST_S3_URL) answered $$code to the bucket's creation"; exit 1 ;; \
	  esac; \
	done; echo "no S3 server at $(ZESTE_TEST_S3_URL)"; exit 1

db-wait: # wait for ZESTE_TEST_DATABASE_URL to answer (any server will do), DB_WAIT seconds at most
	@for i in $$(seq 1 $(DB_WAIT)); do \
	  pg_isready -q -d "$(ZESTE_TEST_DATABASE_URL)" && exit 0; \
	  sleep 1; \
	done; echo "PostgreSQL is not up at $(ZESTE_TEST_DATABASE_URL): run 'make db'"; exit 1

db-down: ## stop it (its data is in memory: gone)
	docker compose down

# --- the book ----------------------------------------------------------

book: book-api d2-check ## build the book (book/book), its API documentation in book/book/api
	MDBOOK_PREPROCESSOR__D2__D2=$(D2) $(MDBOOK) build book
	cp book/agents/AGENTS.md $(BOOK_LLMS_DIR)/llms.txt $(BOOK_LLMS_DIR)/llms-full.txt book/book/

book-serve: book-api d2-check ## serve the book on http://127.0.0.1:3000 (BOOK_HOST, BOOK_PORT)
	MDBOOK_PREPROCESSOR__D2__D2=$(D2) $(MDBOOK) serve book -n $(BOOK_HOST) -p $(BOOK_PORT)

# The files for coding agents (book/src/agents.md): AGENTS.md, written by
# hand, and llms.txt and llms-full.txt, which the book's preprocessor
# tools/book-llms writes from the pages into BOOK_LLMS_DIR as the book is
# built. mdbook copies no `.md` of its own and empties book/book at each
# build, so they are copied after it, to the site's root (`book-serve`
# goes without them).
BOOK_LLMS_DIR = target/book-llms

# The book links to zeste's API documentation (book/STYLE.md, "Links to the
# API"): zeste's own crates, not the sample's, in a target directory of their
# own so that `make doc`'s crates stay out of it. mdbook empties book/book at
# every build, `serve` included, so the documentation reaches book/book/api
# as a file of the book: book/src/api is a link to it, copied like an image.
# It is what the site publishes under /api/ (.gitlab-ci.yml): the links are
# checked against what is published. rustdoc writes no index at its root:
# api/index.html opens the facade crate's page.
BOOK_API_DIR = target/book-api
BOOK_API_CRATES = -p zeste -p zeste-core -p zeste-api -p zeste-db -p zeste-query -p zeste-auth -p zeste-macros -p zeste-cli

book-api: # zeste's crates' API documentation, for the book's links, warnings as errors
	CARGO_TARGET_DIR=$(BOOK_API_DIR) RUSTDOCFLAGS="-D warnings" $(CARGO) doc $(BOOK_API_CRATES) --no-deps --all-features
	printf '<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="0; url=zeste/index.html"><a href="zeste/index.html">zeste</a>\n' > $(BOOK_API_DIR)/doc/index.html
	ln -sfn ../../$(BOOK_API_DIR)/doc book/src/api

book-clean:
	rm -rf book/book book/src/api book/src/d2 target/book-d2

# The book's diagrams are drawn by D2 when it is built (tools/book-d2):
# a binary of its own, installed as any tool, the CI's included.
D2 ?= d2
D2_MIN = 0.9.0

d2-check: # D2 is there, recent enough for the book's diagrams
	@v=$$($(D2) --version 2>/dev/null) || { \
	  echo "The book's diagrams need D2 $(D2_MIN) or later, and '$(D2)' is not found."; \
	  echo "Install it: curl -fsSL https://d2lang.com/install.sh | sh -s --   (https://d2lang.com/tour/install)"; \
	  exit 1; }; \
	v=$${v#v}; \
	if [ "$$(printf '%s\n' "$(D2_MIN)" "$$v" | sort -V | head -n1)" != "$(D2_MIN)" ]; then \
	  echo "The book's diagrams need D2 $(D2_MIN) or later; '$(D2)' is $$v."; exit 1; fi

# --- the sample --------------------------------------------------------

sample: sample-check ## build the sample and check its migrations

openapi-ts: ## the sample's OpenAPI document through openapi-typescript and tsc (needs Node; by hand, not in ci)
	tools/openapi-ts.sh

sample-check: ## the sample: lint, changes without a migration
	$(SAMPLE) check

sample-migrate: db-wait ## migrate DATABASE_URL
	DATABASE_URL=$(DATABASE_URL) $(SAMPLE) migrate

sample-status: db-wait ## what DATABASE_URL has applied
	DATABASE_URL=$(DATABASE_URL) $(SAMPLE) status

sample-seed: sample-migrate ## migrate DATABASE_URL and load seed.sql
	psql -q -v ON_ERROR_STOP=1 "$(DATABASE_URL)" -f sample/seed.sql

sample-openapi: ## print the sample's OpenAPI document
	$(SAMPLE) openapi

sample-serve: db-wait ## serve the sample on BIND (actix)
	DATABASE_URL=$(DATABASE_URL) BIND=$(BIND) $(SAMPLE) serve

sample-serve-axum: db-wait ## serve the sample on BIND (axum)
	DATABASE_URL=$(DATABASE_URL) BIND=$(BIND) $(CARGO) run -q -p sample \
	  --no-default-features --features axum -- serve
