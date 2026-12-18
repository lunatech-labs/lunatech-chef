#!/usr/bin/env bash
# Smoke tests of the Rust service (step 4). READ-ONLY: they only issue GET requests (and one unsigned
# POST to /slack, which must be refused and writes nothing), so they may be run against
# staging AND right after the production cut-over (runbook/switch.md). Never run them against a
# system you are not allowed to read. No secret is written to the repository: tokens come from
# the environment.
#
#   BASE_URL=https://staging.example ADMIN_TOKEN=... NORMAL_TOKEN=... ./smoke.sh
#
# Expected statuses come from the golden data of the legacy, except the ones marked "(legacy code, not
# in the golden)" below: those are read from the legacy routing (Application.kt adminOnlyWrites: any
# signed-in user may read) and were not captured.
#
# ADMIN_TOKEN and NORMAL_TOKEN are Keycloak access tokens of an admin and of a normal user (log in
# to the application and copy the bearer token, or ask the realm for one). Without a token the
# checks that need it are reported as SKIPPED, which is not a pass: a go/no-go needs none skipped.
set -u
BASE_URL="${BASE_URL:?set BASE_URL, for example http://localhost:8080}"
BASE_URL="${BASE_URL%/}"
pass=0; fail=0; skip=0
check() { # name expected_status actual_status [extra-failure-text]
  if [ "$2" = "$3" ]; then echo "PASS  $1 ($3)"; pass=$((pass+1)); else echo "FAIL  $1: expected $2, got $3 $4"; fail=$((fail+1)); fi
}
skipped() { echo "SKIP  $1 (no token)"; skip=$((skip+1)); }
status() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
body() { curl -s "$@"; }

# anonymous
check "health-check" 200 "$(status "$BASE_URL/health-check")"
check "the application page" 200 "$(status "$BASE_URL/")"
body "$BASE_URL/" | grep -qi '<div id="root">' && echo "PASS  the page is the single-page application" && pass=$((pass+1)) || { echo "FAIL  the page is not the single-page application"; fail=$((fail+1)); }
check "offices need a login" 401 "$(status "$BASE_URL/offices")"
check "me needs a login" 401 "$(status "$BASE_URL/me")"
check "reports need a login" 401 "$(status "$BASE_URL/reports?year=2026&month=1")"
check "the Slack callback refuses an unsigned request (legacy code, not in the golden)" 401 "$(status -X POST -d 'payload={}' "$BASE_URL/slack")"

# a normal user
if [ -n "${NORMAL_TOKEN:-}" ]; then
  A=(-H "Authorization: Bearer $NORMAL_TOKEN")
  check "normal: me" 200 "$(status "${A[@]}" "$BASE_URL/me")"
  check "normal: offices (read)" 200 "$(status "${A[@]}" "$BASE_URL/offices")"
  check "normal: schedules with attendance (not in the golden without parameters)" 200 "$(status "${A[@]}" "$BASE_URL/schedulesWithAttendanceInfo")"
  check "normal: the user list is for admins" 403 "$(status "${A[@]}" "$BASE_URL/users")"
  check "normal: reports are for admins" 403 "$(status "${A[@]}" "$BASE_URL/reports?year=2026&month=1")"
else skipped "normal user checks"; fi

# an admin
if [ -n "${ADMIN_TOKEN:-}" ]; then
  A=(-H "Authorization: Bearer $ADMIN_TOKEN")
  check "admin: me" 200 "$(status "${A[@]}" "$BASE_URL/me")"
  check "admin: offices (golden: normal only)" 200 "$(status "${A[@]}" "$BASE_URL/offices")"
  check "admin: dishes (golden: normal only)" 200 "$(status "${A[@]}" "$BASE_URL/dishes")"
  check "admin: menus" 200 "$(status "${A[@]}" "$BASE_URL/menus")"
  check "admin: schedules" 200 "$(status "${A[@]}" "$BASE_URL/schedules")"
  check "admin: recurrent schedules (legacy code, not in the golden)" 200 "$(status "${A[@]}" "$BASE_URL/recurrentschedules")"
  check "admin: users" 200 "$(status "${A[@]}" "$BASE_URL/users")"
  check "admin: report without parameters is a 400" 400 "$(status "${A[@]}" "$BASE_URL/reports")"
  # the report: 200, the xlsx content type, and a body that is the base64 of a zip ("PK")
  tmp="$(mktemp)"; code="$(curl -s -o "$tmp" -w '%{http_code}|%{content_type}' "${A[@]}" "$BASE_URL/reports?year=$(date +%Y)&month=$(date +%-m)")"
  check "admin: report status and type" "200|application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" "$code"
  head -c 4 "$tmp" | base64 -d 2>/dev/null | head -c 2 | grep -q '^PK' && echo "PASS  the report is the base64 of a workbook" && pass=$((pass+1)) || { echo "FAIL  the report body is not the base64 of a zip"; fail=$((fail+1)); }
  rm -f "$tmp"
else skipped "admin checks"; fi

echo "---"; echo "passed $pass, failed $fail, skipped $skip"
[ "$fail" -eq 0 ] && [ "$skip" -eq 0 ]
