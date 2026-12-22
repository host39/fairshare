#!/usr/bin/env bash
# Runs the app's tests that need a server, against one started here with a database of its own.
# Needs PostgreSQL (DATABASE_URL) and Flutter.
set -euo pipefail
cd "$(dirname "$0")/../.."

: "${DATABASE_URL:=postgres://postgres:postgres@localhost:5432/postgres}"
name="app_e2e_$$"
port="${E2E_PORT:-3099}"
export SPLITSPENDS_E2E_URL="http://localhost:$port"
export SPLITSPENDS_E2E_SMTP="${E2E_SMTP_PORT:-1099}"
work="$(mktemp -d)"
server=""

finish() {
  [[ -z "$server" ]] || kill "$server" 2>/dev/null || true
  wait 2>/dev/null || true
  psql -q "$DATABASE_URL" -c "DROP DATABASE IF EXISTS \"$name\" WITH (FORCE)" || true
  rm -rf "$work"
}
trap finish EXIT

psql -q "$DATABASE_URL" -c "CREATE DATABASE \"$name\""
cargo build -q -p fairshare-api --bin server

read -r user password host dbport < <(python3 - "$DATABASE_URL" <<'PY'
import sys
from urllib.parse import unquote, urlparse
url = urlparse(sys.argv[1])
print(unquote(url.username or "postgres"), unquote(url.password or "-"), url.hostname, url.port or 5432)
PY
)
env -u DATABASE_URL \
  DB_NAME="$name" DB_USER="$user" DB_PASSWORD="$password" DB_HOST="$host" DB_PORT="$dbport" \
  PORT="$port" BASE_URL="$SPLITSPENDS_E2E_URL" SIGNUP_MODE=open DATA_DIR="$work" \
  AUTH_SMTP_URL="smtp://localhost:$SPLITSPENDS_E2E_SMTP" \
  bash scripts/with-env.sh apps/api/.env.sample target/debug/server >"$work/server.log" 2>&1 &
server=$!

for _ in $(seq 60); do
  curl -sf "$SPLITSPENDS_E2E_URL/health/ready" >/dev/null && break
  kill -0 "$server" 2>/dev/null || break
  sleep 0.5
done
curl -sf "$SPLITSPENDS_E2E_URL/health/ready" >/dev/null || { cat "$work/server.log"; exit 1; }

(cd packages/client && flutter test --concurrency=1 test/e2e) || { tail -50 "$work/server.log"; exit 1; }
