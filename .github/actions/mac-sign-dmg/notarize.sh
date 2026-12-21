#!/bin/bash
# notarize.sh <file>: submits the file to Apple's notary service and waits for
# its verdict (KEY_ID, ISSUER_ID and the key in $RUNNER_TEMP, as the action
# sets them). notarytool's own --timeout covers only the wait for the verdict;
# an upload that hangs (once over two hours at "initiating connection") is
# stopped here after 35 minutes and tried once more.
set -euo pipefail
file=$1
limit=$((35 * 60))
for attempt in 1 2; do
  xcrun notarytool submit "$file" \
    --key "$RUNNER_TEMP/asc_api_key.p8" --key-id "$KEY_ID" --issuer "$ISSUER_ID" \
    --wait --timeout 30m &
  pid=$!
  waited=0
  while kill -0 "$pid" 2>/dev/null && [ "$waited" -lt "$limit" ]; do
    sleep 10
    waited=$((waited + 10))
  done
  if kill -0 "$pid" 2>/dev/null; then
    # xcrun runs notarytool as its child: stop both.
    pkill -TERM -P "$pid" 2>/dev/null || true
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    echo "::warning::notarytool still running after $((limit / 60)) minutes (attempt $attempt of 2): stopped"
    continue
  fi
  wait "$pid"   # notarytool's own result
  exit 0
done
echo "::error::notarizing $file hung twice"
exit 1
