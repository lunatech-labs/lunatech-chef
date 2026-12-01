#!/usr/bin/env bash
# Capture the legacy screens (S-01..S-23) as golden data: screenshots, visible text, API calls.
#
# Run run_capture.sh first: the screens show the data it leaves in the isolated "lunatech-chef-golden"
# database. This script:
#   1. starts the dev Postgres + Keycloak (docker compose) and the legacy on port 8090, jobs disabled
#   2. builds the SPA into capture/out/spa (NOT frontend/build) pointing at 8090, serves it on port 3000
#   3. runs Playwright (capture/screens) as anonymous, admin, normal and unverified fixture users
#
# Read-only on the app: no Delete click, no valid form submitted. Local URLs only.
# Note: needs frontend/node_modules (installed with "npm ci" in frontend/ if missing; git-ignored).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(git -C "$HERE" rev-parse --show-toplevel)"
OUT="$HERE/out"
cd "$ROOT"
source "$HERE/env.sh"

[ -f "$OUT/state.json" ] || { echo "Run run_capture.sh first (no $OUT/state.json)" >&2; exit 1; }
if lsof -nP -iTCP:"$SPA_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "Port $SPA_PORT is in use (npm start?). Stop it first: Keycloak only redirects to 3000 or 8080." >&2; exit 1
fi

APP_PID=""; SPA_PID=""
cleanup() {
  [ -n "$SPA_PID" ] && kill "$SPA_PID" 2>/dev/null || true
  [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

echo "== containers"
docker compose up -d postgres keycloak
wait_for "http://localhost:8081/realms/lunatech" 120

echo "== legacy on $APP_PORT"
[ -x build/install/lunatech-chef/bin/lunatech-chef ] || ./gradlew --no-daemon -q installDist
build/install/lunatech-chef/bin/lunatech-chef >"$OUT/app-screens.log" 2>&1 &
APP_PID=$!
wait_for "http://localhost:$APP_PORT/health-check" 120

echo "== SPA build into $OUT/spa, served on $SPA_PORT"
[ -d frontend/node_modules ] || npm ci --prefix frontend
(
  cd frontend
  REACT_APP_BASE_URL="http://localhost:$APP_PORT" \
  REACT_APP_REALMS_URL="http://localhost:8081/realms/lunatech" \
  REACT_APP_CLIENT_ID=lunachef \
    npx --no-install vite build --outDir "$OUT/spa" --emptyOutDir --logLevel warn
)
(cd frontend && exec npx --no-install vite preview --outDir "$OUT/spa" --port "$SPA_PORT" --strictPort) >"$OUT/spa.log" 2>&1 &
SPA_PID=$!
wait_for "http://localhost:$SPA_PORT/" 60

echo "== playwright"
(cd "$HERE/screens" && npm install --silent --no-audit --no-fund && npx --no-install playwright install chromium >/dev/null)
GOLDEN_SPA_URL="http://localhost:$SPA_PORT" node "$HERE/screens/capture-screens.mjs"

echo "== done. Screens under .modernisation/golden/S-*/, logs in $OUT"
