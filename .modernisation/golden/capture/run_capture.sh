#!/usr/bin/env bash
# Capture golden datasets from a LOCAL legacy Lunatech Chef.
#
# What it does:
#   1. starts the dev Postgres + Keycloak (docker compose) and a throwaway Mailpit (local SMTP sink)
#   2. recreates an isolated database "lunatech-chef-golden" (your dev database is not touched)
#   3. builds the legacy with installDist and starts it like production does, on port 8090
#      phase 1: all jobs disabled -> capture.py api
#      phase 2: B-01 and B-02 enabled at one fixed minute -> capture.py jobs
#   4. stops the app and Mailpit
#
# Safety: Slack is disabled (its base URL is hard-coded to slack.com), mail goes to the local
# Mailpit only, every URL is localhost. No secret is needed: the values below are local dummies.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(git -C "$HERE" rev-parse --show-toplevel)"
OUT="$HERE/out"
mkdir -p "$OUT"
cd "$ROOT"

source "$HERE/env.sh"

APP_PID=""
cleanup() {
  [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null || true
  docker rm -f chef-golden-mailpit >/dev/null 2>&1 || true
}
trap cleanup EXIT

start_app() { # log file
  build/install/lunatech-chef/bin/lunatech-chef >"$1" 2>&1 &
  APP_PID=$!
  wait_for "http://localhost:$APP_PORT/health-check" 120
}

stop_app() {
  kill "$APP_PID"; wait "$APP_PID" 2>/dev/null || true; APP_PID=""
}

echo "== containers"
docker compose up -d postgres keycloak
docker rm -f chef-golden-mailpit >/dev/null 2>&1 || true
docker run -d --name chef-golden-mailpit -p 1025:1025 -p 8025:8025 \
  -e MP_SMTP_AUTH_ACCEPT_ANY=1 -e MP_SMTP_AUTH_ALLOW_INSECURE=1 axllent/mailpit:v1.21 >/dev/null
wait_for "http://localhost:8081/realms/lunatech" 120
wait_for "http://localhost:8025/api/v1/messages" 30

echo "== isolated database $GOLDEN_DB"
docker compose exec -T postgres dropdb -U postgres --if-exists "$GOLDEN_DB"
docker compose exec -T postgres createdb -U postgres -O lunatech-chef-api "$GOLDEN_DB"

echo "== build legacy (installDist, as on Clever Cloud)"
./gradlew --no-daemon -q installDist

rm -f "$OUT/state.json"
{
  echo "capturedAt: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "localDate: $(date +%Y-%m-%d)"
  echo "timezone: $(date +%Z) ($(readlink /etc/localtime 2>/dev/null | sed 's|.*zoneinfo/||'))"
  echo "headCommit: $(git rev-parse HEAD) (legacy code as of the baseline in STATE.md, see workingTreeLegacyClean)"
  echo "captureScriptsSha: $(cat "$HERE"/*.py "$HERE"/*.sh "$HERE"/screens/*.mjs | shasum -a 256 | cut -c1-16) (uncommitted changes: $(git status --porcelain -- "$HERE" | grep -v /out/ | wc -l | tr -d ' '))"
  echo "workingTreeLegacyClean: $(git status --porcelain -- . ':!.modernisation' ':!.claude' ':!CLAUDE.md' ':!.gitignore' | wc -l | tr -d ' ') changed legacy files"
  java $JAVA_OPTS -XshowSettings:properties -version 2>&1 | grep -E 'java.version |user.language|user.country' | sed 's/^ *//'
} > "$HERE/../MANIFEST.txt"

echo "== phase 1: HTTP interfaces"
start_app "$OUT/app-phase1.log"
python3 -I "$HERE/capture.py" api
stop_app

echo "== phase 2: jobs"
FIRE_AT=$(( ( $(date +%s) / 60 + 3 ) * 60 ))   # start of the minute, 2-3 minutes from now
CRON="0 $(date -r "$FIRE_AT" +%-M) $(date -r "$FIRE_AT" +%-H) * * ?"
echo "crons fire at $(date -r "$FIRE_AT" +%H:%M) local: $CRON"
export RECURRENT_SCHEDULES_ENABLED=true RECURRENT_SCHEDULES_CRON="$CRON"
export MONTHLY_REPORTS_ENABLED=true MONTHLY_REPORTS_CRON="$CRON"
export GOLDEN_FIRE_AT=$FIRE_AT
start_app "$OUT/app-phase2.log"
python3 -I "$HERE/capture.py" jobs
stop_app

echo "== done. Datasets under .modernisation/golden/<interface>/, logs in $OUT"
