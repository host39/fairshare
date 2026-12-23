.PHONY: help install setup dev dev-api dev-web run-api migrate seed migrations test test-server test-bruno audit check app-check app-e2e fmt brand build vault web-build apk ipa docker clean

.DEFAULT_GOAL := help

WITH_API_ENV := bash scripts/with-env.sh apps/api/.env.local
DART_MEMBERS := packages/ledger packages/vault packages/client apps/apk apps/ios apps/web

help:
	@echo "Server"
	@echo "  setup        Install tools, copy the env file, start Postgres and Mailpit, migrate, seed"
	@echo "  dev          Start Postgres and Mailpit, then the API (:3000) and the web app (:4000)"
	@echo "  dev-api      The API only"
	@echo "  migrate      Apply migrations + readonly grants"
	@echo "  seed         Apply local SQL seed files"
	@echo "  migrations   Scaffold a migration pair (name=<name>)"
	@echo "  check        Format, lint, unit tests, and dependency boundaries"
	@echo "  test         Unit tests"
	@echo "  test-server  Every test, with Postgres (creates and drops its own databases)"
	@echo "  test-bruno   Requests against a running server"
	@echo "  audit        Dependency advisories, licenses, and sources (needs cargo-deny and the network)"
	@echo "  build        Release binaries of the server and the MCP program"
	@echo "Apps (need Flutter)"
	@echo "  app-check    Format, analyze and test the Flutter packages"
	@echo "  app-e2e      The app against a server it starts (needs Postgres)"
	@echo "  dev-web      The web app against the local API"
	@echo "  vault        Build the encryption module of the web app"
	@echo "  web-build    Build the web app into apps/web/build/web"
	@echo "  apk          Build the Android app into apps/apk/build"
	@echo "  ipa          Build the unsigned iPhone app into dist (needs macOS and Xcode)"
	@echo "Both"
	@echo "  docker       Build the image"
	@echo "  brand        Rebuild the brand kit and put its icons into the apps"
	@echo "  clean        Delete build output, tools, and the database volume"

install:
	pnpm install
	cargo fetch

setup: install
	cp -n apps/api/.env.sample apps/api/.env.local 2>/dev/null || true
	pnpm db:start
	$(MAKE) --no-print-directory migrate
	$(MAKE) --no-print-directory seed

dev:
	pnpm db:start
	$(MAKE) --no-print-directory -j 2 run-api dev-web

dev-api:
	pnpm db:start
	$(MAKE) --no-print-directory run-api

dev-web: vault
	cd apps/web && flutter run -d web-server --web-port 4000 --dart-define=FAIRSHARE_URL=http://localhost:3000

run-api:
	bash scripts/dev-api.sh

migrate:
	$(WITH_API_ENV) cargo run -q -p fairshare-database --bin migrate

seed:
	$(WITH_API_ENV) cargo run -q -p fairshare-database --bin seed

migrations:
	bash packages/database/scripts/generate-migration.sh $(name)

test:
	cargo test --workspace

# Each database test makes and drops a database of its own on this server.
test-server: export DATABASE_URL ?= postgres://postgres:postgres@localhost:5432/postgres
test-server:
	$(WITH_API_ENV) cargo test --workspace -- --include-ignored

test-bruno:
	bash scripts/test-bruno.sh

check:
	cargo fmt --all
	pnpm check:fix:all
	pnpm check:markdown:fix
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	cargo clippy -p fairshare-api --all-targets --no-default-features --features methods -- -D warnings
	bash scripts/lint-rust-imports.sh
	$(MAKE) --no-print-directory test
	pnpm boundaries

# The Security workflow runs the same check; `deny.toml` holds the rules.
audit:
	@command -v cargo-deny >/dev/null || (echo "Install cargo-deny first: cargo install --locked cargo-deny" && false)
	cargo deny --all-features check

app-check:
	dart format --output=none --set-exit-if-changed $(DART_MEMBERS)
	for member in $(DART_MEMBERS); do (cd $$member && flutter analyze) || exit 1; done
	scripts/fonts/fallback.sh check
	cd packages/ledger && dart test -p vm,node
	cd packages/vault && dart test
	cd packages/client && flutter test

app-e2e:
	bash scripts/ci/app-e2e.sh

fmt:
	cargo fmt --all
	for member in $(DART_MEMBERS); do (cd $$member && dart fix --apply >/dev/null) || exit 1; done
	dart format $(DART_MEMBERS)

brand:
	python3 docs/brand/scripts/build.py
	python3 scripts/brand/render.py

build:
	cargo build --release --locked -p fairshare-api -p fairshare-mcp-stdio -p fairshare-database

web-build: vault
	cd apps/web && flutter build web --release --no-web-resources-cdn

# The encryption module of the web app. Phones and tests build theirs by themselves.
vault:
	bash scripts/build-vault.sh

apk:
	cd apps/apk && flutter build apk --release

ipa:
	bash scripts/release/ipa.sh dist/fairshare-ios-unsigned.ipa

docker:
	docker build -f apps/api/Dockerfile -t fairshare:local .

clean:
	docker compose down -v
	cargo clean
	rm -rf node_modules
