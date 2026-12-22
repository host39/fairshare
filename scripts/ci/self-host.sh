#!/usr/bin/env bash
# Starts deploy/compose.yml from the image fairshare:local with throwaway secrets, then checks that
# the server is healthy, serves the web app, and that a backup can be restored. Deletes everything
# afterwards. For CI: it refuses to run where deploy/.env exists.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if [[ -e deploy/.env ]]; then
  echo "self-host.sh: deploy/.env exists, and this script would replace it" >&2
  exit 1
fi

compose() { docker compose -f deploy/compose.yml "$@"; }
psql() { compose exec -T postgres psql -v ON_ERROR_STOP=1 -U fairshare -d fairshare -qtAc "$1"; }
cleanup() {
  status=$?
  if ((status != 0)); then compose logs --tail 60 || true; fi
  compose down --volumes || true
  rm -f deploy/.env
}
trap cleanup EXIT

sed -e "s|^DB_PASSWORD=.*|DB_PASSWORD=$(openssl rand -hex 24)|" \
  -e "s|^AUTH_ENCRYPTION_KEY=.*|AUTH_ENCRYPTION_KEY=$(openssl rand -base64 32 | tr '+/' '-_' | tr -d '=')|" \
  -e "s|^AUTH_EMAIL_SECRET=.*|AUTH_EMAIL_SECRET=$(openssl rand -hex 32)|" \
  -e "s|^AUTH_SETUP_TOKEN=.*|AUTH_SETUP_TOKEN=$(openssl rand -hex 24)|" \
  deploy/.env.example >deploy/.env

# --wait uses the health checks in the image and the compose file.
compose up --detach --no-build --wait --wait-timeout 180
curl -fsS http://127.0.0.1:3000/health/ready
curl -fsS http://127.0.0.1:3000/api/v1/config
curl -fsS http://127.0.0.1:3000/ | grep -q flutter
echo

echo "Backing up and restoring"
psql "CREATE TABLE public.restore_check AS SELECT 'kept' AS value"
compose exec -T backup sh -c 'rm -f /backups/database-*'
compose restart backup
dump=""
for _ in $(seq 1 30); do
  dump=$(compose exec -T backup sh -c 'ls /backups/database-*.dump 2>/dev/null' || true)
  [[ -n "$dump" ]] && break
  sleep 1
done
[[ -n "$dump" ]] || { echo "no backup was written" >&2; exit 1; }

compose stop server
psql "DROP TABLE public.restore_check"
# The command docs/HOSTING.md gives.
compose exec -T backup pg_restore --clean --if-exists --exit-on-error -h postgres -U fairshare -d fairshare "$dump"
[[ "$(psql "SELECT value FROM public.restore_check")" == kept ]]
compose up --detach --no-build --wait --wait-timeout 60 server
echo "ok"
