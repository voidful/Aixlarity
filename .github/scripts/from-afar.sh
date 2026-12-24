#!/bin/sh
# Somebody's other device, and a colleague who may only look, reach the screen under a
# public address. Whatever brings them here has to end at port 4767 of this computer:
#
#   .github/scripts/from-afar.sh <aixlarity> <https://address>
set -eu
aixlarity=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
outside=$2
place=$(mktemp -d)
trap 'kill "$page" 2>/dev/null || true; rm -rf "$place"' EXIT
page=
mkdir "$place/project"
cd "$place/project"
git init -q
echo hello >hello.txt
git add .
git -c user.name=test -c user.email=test@example.invalid commit -qm first
cat >"$place/goal.json" <<'GOAL'
{"title": "A question", "executor": "fake", "tickets": [
  {"id": "one", "title": "Colour", "instructions": "ask Which colour?\nwrite one.md one",
   "mandate": {"write": ["one.md"]}, "checks": [{"name": "there", "run": "test -f one.md"}]}]}
GOAL
"$aixlarity" trust set trusted "$PWD" >/dev/null
"$aixlarity" ui --port 4767 --no-open --at "$outside" >"$place/said" &
page=$!
for try in $(seq 20); do grep -q 'on another device' "$place/said" && break; sleep 1; done
code=$(sed -n "s|.*on another device: $outside/#enter=\([^&]*\)&.*|\1|p" "$place/said")
[ -n "$code" ]

curl -fsS --retry 20 --retry-delay 2 --retry-all-errors "$outside/" | grep -q Aixlarity
enter() { curl -fsS -H "Origin: $outside" --data-binary "$1" "$outside/api/enter" | jq -r .key; }
call() { # key, method, params
	jq -nc --arg project "$(pwd -P)" --arg method "$2" --argjson params "$3" '{$project, $method, $params}' |
		curl -fsS -H "Origin: $outside" -H "Authorization: Bearer $1" --data-binary @- "$outside/api/call"
}
mine=$(enter "$code")
goal=$(call "$mine" goals/create "$(jq -nc --rawfile json "$place/goal.json" '{$json}')" | jq -r .result.goal.id)
about='{"goal": "'$goal'"'
invitation=$(call "$mine" share/link "$about, \"guest\": true}" | jq -r '.result.link | capture("#enter=(?<code>[^&]*)").code')
theirs=$(enter "$invitation")
call "$mine" goals/command "$about, \"command\": {\"do\": \"mode\", \"mode\": \"running\"}}" | jq -e .result >/dev/null
for try in $(seq 30); do
	call "$theirs" goals/view "$about}" >"$place/view"
	grep -q 'Which colour' "$place/view" && break
	sleep 1
done
grep -q 'Which colour' "$place/view"
echo "The colleague sees what the agents ask."
call "$theirs" goals/command "$about, \"command\": {\"do\": \"mode\", \"mode\": \"paused\"}}" |
	jq -e '.error == "You can look at this goal, but not change it"' >/dev/null
echo "The colleague cannot change anything."
curl -s -o /dev/null -w '%{http_code}\n' "$outside/api/call" -d '{}' | grep -qx 401
echo "Nobody else gets in."
