#!/usr/bin/env bash
# Capture B-03 (Slack lunch reminders), E-02 (the DM) and I-02 (Slack Web API use) against a TEST Slack workspace.
#
# Never the Lunatech workspace. The legacy Slack base URL is hard-coded to slack.com (SlackApiClient.kt:55), so the
# legacy really calls Slack: the token decides which workspace receives the messages.
#
# Secrets stay outside the repo, in $CHEF_SLACK_ENV (default ~/.config/chef-golden/slack.env):
#   SLACK_TEST_TEAM_ID=T0123456789      # id of the test workspace; the script refuses any other
#   SLACK_TEST_TOKEN=xoxb-...           # bot token of the test app
#   SLACK_TEST_EMAIL=you@example.com    # email of your member account in the test workspace
# The member email is replaced by slack-member@example.test in the golden data.
#
# Order: run_capture.sh, then run_screens.sh, then this, on the same day. This run changes the golden database
# (the Slack sync marks every fixture user inactive), so re-run the first two before capturing screens again.
#
#   1. starts Postgres + Keycloak, the legacy on 8090 with the bot disabled -> capture.py slack-setup
#   2. restarts it with the bot enabled and SLACKBOT_CRON every 2 minutes  -> capture.py slack-runs (4 runs)
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(git -C "$HERE" rev-parse --show-toplevel)"
OUT="$HERE/out"
cd "$ROOT"
source "$HERE/env.sh"

SECRETS="${CHEF_SLACK_ENV:-$HOME/.config/chef-golden/slack.env}"
[ -f "$OUT/state.json" ] || { echo "Run run_capture.sh first (no $OUT/state.json)" >&2; exit 1; }
[ -f "$SECRETS" ] || { echo "Missing $SECRETS (see the header of this script)" >&2; exit 1; }
case "$SECRETS" in "$ROOT"/*) echo "Keep $SECRETS outside the repository" >&2; exit 1;; esac
set -a; source "$SECRETS"; set +a
export SLACK_TEST_TEAM_ID SLACK_TEST_TOKEN SLACK_TEST_EMAIL

APP_PID=""
cleanup() { [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null || true; }
trap cleanup EXIT
start_app() { build/install/lunatech-chef/bin/lunatech-chef >"$1" 2>&1 & APP_PID=$!; wait_for "http://localhost:$APP_PORT/health-check" 120; }
stop_app() { kill "$APP_PID"; wait "$APP_PID" 2>/dev/null || true; APP_PID=""; }

echo "== containers"
docker compose up -d postgres keycloak
wait_for "http://localhost:8081/realms/lunatech" 120
[ -x build/install/lunatech-chef/bin/lunatech-chef ] || ./gradlew --no-daemon -q installDist

echo "== setup (bot disabled)"
start_app "$OUT/app-slack-setup.log"
python3 -I "$HERE/capture.py" slack-setup
stop_app
echo "   waiting 70s: Slack rate-limits users.list, which the legacy needs on its first run"
sleep 70

echo "== reminder runs (bot enabled, every 2 minutes, test workspace only)"
export SLACKBOT_ENABLED=true SLACK_USER_TOKEN="$SLACK_TEST_TOKEN" SLACKBOT_CRON="0 0/2 * * * ?"
export GOLDEN_APP_LOG="$OUT/app-slack-runs.log"
# start early in a minute so the app and the snapshot are ready before the first run at :00
while [ "$(date +%-S)" -gt 15 ]; do sleep 1; done
start_app "$GOLDEN_APP_LOG"
python3 -I "$HERE/capture.py" slack-runs
stop_app
# the legacy logs the member's email ("Slack sync marked ..."): mask it in the local logs too
for f in "$OUT"/app-slack-*.log; do
  python3 -I -c 'import sys,re; p,e=sys.argv[1],sys.argv[2]; t=open(p).read(); open(p,"w").write(re.sub(re.escape(e),"slack-member@example.test",t,flags=re.I))' "$f" "$SLACK_TEST_EMAIL"
done

echo "== done. Datasets under .modernisation/golden/B-03/, logs in $OUT"
