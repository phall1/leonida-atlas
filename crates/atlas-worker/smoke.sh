#!/usr/bin/env bash
# End-to-end smoke test against a running Worker (`wrangler dev`, see README).
# Usage: crates/atlas-worker/smoke.sh [base-url]   (default http://127.0.0.1:8850)
set -euo pipefail
B="${1:-http://127.0.0.1:8850}"
fail=0
check() { # label, expected status, grep pattern, curl args...
  local label=$1 want=$2 pattern=$3; shift 3
  local out status
  out=$(curl -s -w '\n%{http_code}' "$@")
  status=${out##*$'\n'}
  if [[ $status == "$want" ]] && grep -q -- "$pattern" <<<"${out%$'\n'*}"; then
    echo "ok   $label"
  else
    echo "FAIL $label: HTTP $status, wanted $want and /$pattern/"; fail=1
  fi
}
MCP=(-X POST "$B/mcp" -H 'content-type: application/json' -H 'accept: application/json, text/event-stream')
META='"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}'

check "health" 200 '"status":"ok"' "$B/api/health"
check "entities sorted by speed" 200 '"coverage":\[{"key":"speedRating"' "$B/api/v1/entities?type=vehicle&sort=speedRating&limit=5"
check "bad request" 400 '"_tag":"BadRequest"' "$B/api/v1/search"
check "unknown api path" 404 '"_tag":"NotFound","path":"/api/nope"' "$B/api/nope"
check "preflight" 204 '' -X OPTIONS "$B/api/v1/search"
check "place page" 200 '<link rel="canonical" href="https://gta.phall.io/places/gtadb:L12">' "$B/places/gtadb:L12"
check "place markdown" 200 '^# The Egret Hotel' "$B/places/gtadb:L12.md"
check "agent search" 200 '^# Search results for: "hypercar"' "$B/.well-known/search?q=hypercar"
check "a2a card" 200 '"protocolVersion": "0.3.0"' "$B/a2a"
check "a2a send" 200 '"role":"agent"' -X POST "$B/a2a" -d '{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"parts":[{"text":"thrax"}]}}}'
check "mcp GET" 405 '' "$B/mcp"
check "mcp discover" 200 '"supportedVersions":\["2026-07-28"' "${MCP[@]}" -H 'mcp-protocol-version: 2026-07-28' -H 'mcp-method: server/discover' \
  -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"server/discover\",\"params\":{$META}}"
check "mcp tools/call (2026-07-28)" 200 '"structuredContent":{"entity":{"id":"vehicle:thrax"' "${MCP[@]}" -H 'mcp-protocol-version: 2026-07-28' \
  -H 'mcp-method: tools/call' -H 'mcp-name: get_entity' \
  -d "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"get_entity\",\"arguments\":{\"id\":\"vehicle:thrax\"},$META}}"

session=$(curl -s -D - -o /dev/null "${MCP[@]}" \
  -d '{"jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"smoke","version":"1"},"capabilities":{}}}' \
  | tr -d '\r' | awk -F': ' 'tolower($1)=="mcp-session-id"{print $2}')
if [[ -n $session ]]; then echo "ok   mcp initialize (session $session)"; else echo "FAIL mcp initialize: no session"; fail=1; fi
S=(-H "mcp-session-id: $session" -H 'mcp-protocol-version: 2025-11-25')
check "mcp initialized" 202 '' "${MCP[@]}" "${S[@]}" -d '{"jsonrpc":"2.0","method":"notifications/initialized"}'
check "mcp tools/list" 200 '"name":"get_entity"' "${MCP[@]}" "${S[@]}" -d '{"jsonrpc":"2.0","id":"l","method":"tools/list"}'
check "mcp tools/call" 200 '"isError":false' "${MCP[@]}" "${S[@]}" \
  -d '{"jsonrpc":"2.0","id":"c","method":"tools/call","params":{"name":"find_entities","arguments":{"type":"vehicle","sort":"speedRating","limit":3}}}'
check "mcp tool error" 200 '"isError":true' "${MCP[@]}" "${S[@]}" \
  -d '{"jsonrpc":"2.0","id":"m","method":"tools/call","params":{"name":"get_entity","arguments":{"id":"vehicle:missing"}}}'

etag=$(curl -s -D - -o /dev/null "$B/api/v1/types" | tr -d '\r' | awk -F': ' 'tolower($1)=="etag"{print $2}')
check "revalidate with ETag" 304 '' -H "if-none-match: $etag" "$B/api/v1/types"
check "If-None-Match: * on a missing place" 404 '"_tag":"NotFound"' -H 'if-none-match: *' "$B/places/nope"
check "POST to an asset path" 405 '' -X POST "$B/nope" -d x
check "q over 200 characters" 400 'at most 200 characters' "$B/api/search?q=$(printf 'a%.0s' {1..300})"
check "body over 64 KB" 413 'PayloadTooLarge' -X POST "$B/api/plan" -H 'content-type: application/json' --data-binary "$(printf ' %.0s' {1..70000})"
check "mcp tool with long text" 200 '"isError":true' "${MCP[@]}" "${S[@]}" \
  -d "{\"jsonrpc\":\"2.0\",\"id\":\"q\",\"method\":\"tools/call\",\"params\":{\"name\":\"search_places\",\"arguments\":{\"q\":\"$(printf 'a%.0s' {1..300})\"}}}"
check "layer features (static)" 200 '"type":"FeatureCollection"' "$B/api/v1/layers/collectibles/features"
check "api docs markdown (static)" 200 'Leonida Atlas API' "$B/api/docs.md"
exit $fail
