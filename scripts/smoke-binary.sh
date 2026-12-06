#!/usr/bin/env bash
set -euo pipefail

work=$(mktemp -d)
pid=
cleanup() {
    if [[ -n $pid ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

cp "${1:?Usage: bash scripts/smoke-binary.sh PATH_TO_BINARY}" "$work/gdrive-s3"
cd "$work"
touch .env
# ponytail: Fixed loopback ports suit a single CI job; allocate ports for parallel runs.
console=http://127.0.0.1:19001
s3=http://127.0.0.1:19000
env -i PATH="$PATH" ADMIN_PASSWORD="$(openssl rand -hex 16)" APP_SECRET="$(openssl rand -hex 32)" \
    ADMIN_LISTEN=127.0.0.1:19001 S3_LISTEN=127.0.0.1:19000 \
    ./gdrive-s3 > server.log 2>&1 &
pid=$!

ready=false
for _ in {1..50}; do
    kill -0 "$pid" 2>/dev/null || break
    if curl -fsS --max-time 1 "$console/" -o index.html 2>/dev/null; then
        ready=true
        break
    fi
    sleep 0.1
done
if [[ $ready != true ]]; then
    tail -n 20 server.log >&2
    exit 1
fi

curl -fsS "$console/buckets/example" -o route.html
cmp index.html route.html
js=$(grep -oE '/_app/immutable/entry/start\.[^" ]+\.js' index.html | sort -u)
css=$(grep -oE '/_app/immutable/assets/[^" ]+\.css' index.html | sort -u)
curl -fsS "$console$js" -o app.js -w '%{content_type}\n' | grep -E '^(application|text)/javascript' >/dev/null
curl -fsS "$console$css" -o app.css -w '%{content_type}\n' | grep '^text/css' >/dev/null
test -s app.js
test -s app.css
test "$(curl -sS -o /dev/null -w '%{http_code}' "$console/_app/missing.js")" = 404
test "$(curl -sS -o /dev/null -w '%{http_code}' "$console/api/auth/me")" = 401
test "$(curl -sS -o /dev/null -w '%{http_code}' "$console/api/missing")" = 404
test "$(curl -sS -o /dev/null -w '%{http_code}' "$s3/")" = 403
printf '%s\n' 'Standalone binary smoke test passed.'
