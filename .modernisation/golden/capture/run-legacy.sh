#!/usr/bin/env bash
# Starts the LEGACY system on an isolated local stack for golden capture, then runs capture.py.
# Local only. Never point this at production. Usage (from the repo root):
#   .modernisation/golden/capture/run-legacy.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
HERE="$ROOT/.modernisation/golden/capture"
RUN="$HERE/.run"            # git-ignored: logs and raw responses
COMPOSE=(docker compose -p chef-golden -f "$HERE/docker-compose.capture.yml")
mkdir -p "$RUN"

cleanup() {
  [[ -n "${APP_PID:-}" ]] && kill "$APP_PID" 2>/dev/null || true
  "${COMPOSE[@]}" down -v >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "== fresh capture stack (ports 55432, 58081, 51025/58025)"
"${COMPOSE[@]}" down -v >/dev/null 2>&1 || true
"${COMPOSE[@]}" up -d

echo "== waiting for Postgres and Keycloak"
for _ in $(seq 1 90); do
  if curl -fsS http://localhost:58081/realms/lunatech/.well-known/openid-configuration >/dev/null 2>&1 \
     && "${COMPOSE[@]}" exec -T postgres pg_isready -q 2>/dev/null; then break; fi
  sleep 2
done

echo "== building the legacy start script (build/install, git-ignored)"
(cd "$ROOT" && ./gradlew -q --no-daemon installDist)

echo "== starting the legacy app on :18080 with capture.conf"
# The build targets JVM 25 (build.gradle.kts toolchain). Use JAVA_HOME if it is 25,
# else the JDK 25 that Gradle's toolchain provisioning downloaded.
if ! "${JAVA_HOME:-/nonexistent}/bin/java" -version 2>&1 | grep -q '"25'; then
  JAVA_BIN="$(find "$HOME"/.gradle/jdks -path '*25*' -type f -name java -perm -u+x 2>/dev/null | grep '/bin/java$' | head -1)"
  [[ -n "$JAVA_BIN" ]] || { echo "No JDK 25 found: set JAVA_HOME to a JDK 25"; exit 1; }
  JDK25="$(dirname "$(dirname "$JAVA_BIN")")"
  export JAVA_HOME="$JDK25"
fi
echo "   JAVA_HOME=$JAVA_HOME"
cd "$ROOT"
JAVA_OPTS="-Dconfig.file=$HERE/capture.conf -Duser.timezone=Europe/Amsterdam -Duser.language=en -Duser.country=NL" \
  build/install/lunatech-chef/bin/lunatech-chef >"$RUN/legacy.log" 2>&1 &
APP_PID=$!
for _ in $(seq 1 60); do
  curl -fsS http://localhost:18080/health-check >/dev/null 2>&1 && break
  sleep 2
done
curl -fsS http://localhost:18080/health-check >/dev/null

echo "== capturing"
python3 -I "$HERE/capture.py" --base http://localhost:18080 --out "$ROOT/.modernisation/golden" --raw "$RUN"
echo "== done; logs in $RUN"
