# Local-only environment for the golden capture scripts. Sourced by run_capture.sh and run_screens.sh.
# Every value is a local dummy or points at localhost. No real secret belongs here.
GOLDEN_DB=lunatech-chef-golden
APP_PORT=8090
SPA_PORT=3000   # must be 3000 or 8080: the only redirect URIs the local Keycloak realm accepts

export POSTGRESQL_ADDON_HOST=localhost POSTGRESQL_ADDON_PORT=5432 POSTGRESQL_ADDON_DB=$GOLDEN_DB
export POSTGRESQL_ADDON_USER=lunatech-chef-api POSTGRESQL_ADDON_PASSWORD=""
export JWK_PROVIDER="http://localhost:8081/realms/lunatech/protocol/openid-connect/certs"
export JWK_ISSUER="http://localhost:8081/realms/lunatech"
export PORT=$APP_PORT
export MAILPACE_SMTP_SERVER=localhost SENDGRID_PORT=1025 MAILPACE_API_KEY=golden-local-dummy
export EMAIL_RECIPIENTS=golden-report@example.test
export SLACKBOT_ENABLED=false SLACK_USER_TOKEN="" SLACK_SIGNING_SECRET=golden-local-signing-secret
export RECURRENT_SCHEDULES_ENABLED=false MONTHLY_REPORTS_ENABLED=false
export GOLDEN_DB GOLDEN_APP_URL="http://localhost:$APP_PORT"
# Week numbers in the report sheet names depend on the JVM locale: pin the legacy en_NL (parity.md, D-09)
export JAVA_OPTS="-Duser.language=en -Duser.country=NL"

wait_for() { # url, seconds
  for _ in $(seq "$2"); do curl -sf -o /dev/null "$1" && return 0; sleep 1; done
  echo "Timed out waiting for $1" >&2; return 1
}
