#!/bin/sh
# Somebody without Claude Code gets it with the buttons of the page, as far as this goes
# without an account: its maker's installer, and the address of its maker's login.
#
#   .github/scripts/get-claude.sh <aixlarity>
#
# This installs Claude Code, so it is meant for a machine that is thrown away.
set -eu
aixlarity=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
place=$(mktemp -d)
trap 'kill "$page" 2>/dev/null || true; rm -rf "$place"' EXIT
page=
cd "$place"
git init -q
here=http://127.0.0.1:4770
"$aixlarity" ui --port 4770 --no-open >said &
page=$!
for try in $(seq 20); do grep -q '#enter=' said && break; sleep 1; done
code=$(sed -n 's/.*#enter=\([^&]*\)&.*/\1/p' said | head -n 1)
key=$(curl -fsS -H "Origin: $here" --data-binary "$code" "$here/api/enter" | jq -r .key)
call() { # method, params
	jq -nc --arg method "$1" --argjson params "$2" '{$method, $params}' |
		curl -fsS -H "Origin: $here" -H "Authorization: Bearer $key" --data-binary @- "$here/api/call"
}
problem='.result.executors[] | select(.id == "claude") | .problem'
who='{"executor": "claude"}'

call goals/executors '{}' | jq -e "$problem | .help == \"install\""
call goals/help "$who" >answer
jq -c "$problem" answer
jq -e "$problem | .help == \"sign_in\"" answer
~/.local/bin/claude --version
echo "Claude Code is installed, and has nobody signed in."

call goals/help "$who" >answer &
login=$!
for try in $(seq 30); do
	call goals/helping '{}' >progress
	jq -e '.result.address // empty | test("^https://claude\\.(ai|com)/")' progress && break
	sleep 1
done
jq -e .result.address progress >/dev/null
call goals/help_stop '{}' >/dev/null
wait "$login"
jq -e "$problem | .help == \"sign_in\"" answer
if pgrep -f 'claude auth login'; then exit 1; fi
echo "Its login says where to go on, and ends when it should."
