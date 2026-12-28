#!/usr/bin/env bash
# Called on an otherwise empty Linux runner with an Aixlarity binary and
# cloudflared. Quick Tunnel may return a name long before it is reachable:
# https://github.com/cloudflare/cloudflared/issues/1835
set -euo pipefail
program=$1
connector=$2
work=$(mktemp -d)
probe=
tunnel=
cleanup() {
	if [[ -n "$probe" ]]; then kill "$probe" 2>/dev/null || true; fi
	if [[ -n "$tunnel" ]]; then kill "$tunnel" 2>/dev/null || true; fi
	rm -rf -- "$work"
}
trap cleanup EXIT

# The sign-in code is short lived. Until an HTTPS request reaches this exact
# runner, expose only a random marker from an otherwise empty directory.
mkdir "$work/public" "$work/dns"
python3 -c 'import secrets; print(secrets.token_hex(16))' > "$work/public/ready.txt"
python3 -m http.server 4767 --bind 127.0.0.1 --directory "$work/public" >/dev/null 2>&1 &
probe=$!
curl -fs --noproxy 127.0.0.1 --retry 5 --retry-delay 1 --retry-connrefused --max-time 3 \
	http://127.0.0.1:4767/ready.txt | cmp - "$work/public/ready.txt"
kill -0 "$probe"

"$connector" tunnel --no-autoupdate --url http://127.0.0.1:4767 >"$work/log" 2>&1 &
tunnel=$!
for try in {1..60}; do
	kill -0 "$tunnel"
	if address=$(grep -Eom1 'https://[a-z0-9]+(-[a-z0-9]+)+\.trycloudflare\.com' "$work/log"); then break; fi
	sleep 1
done
if [[ ! "$address" =~ ^https://[a-z0-9]+(-[a-z0-9]+)+\.trycloudflare\.com$ ]]; then
	echo '::error::No temporary tunnel address was issued.'
	exit 1
fi
echo "::add-mask::${address#https://}"

# A DNS answer or an edge error page alone cannot prove the route is ready.
# Do not follow redirects, disable TLS verification or print the response.
reaches_runner() {
	local status
	if status=$(curl -s --max-time 5 --max-filesize 4096 -o "$work/reply" -w '%{http_code}' "$address/ready.txt"); then
		result="HTTP $status"
		[[ "$status" == 200 ]] && cmp -s "$work/reply" "$work/public/ready.txt"
	else
		result="curl exit $?"
		return 1
	fi
}

# Keep this one address. Restarting would begin DNS publication all over
# again. Occasionally try the provider's DNS over HTTPS as well. Only pass
# its curl settings to the permission checks when that exact route worked.
printf '%s\n' 'doh-url = "https://cloudflare-dns.com/dns-query"' > "$work/dns/.curlrc"
started=$SECONDS
next=$started
while true; do
	kill -0 "$tunnel"
	kill -0 "$probe"
	if reaches_runner; then break; fi
	if (( SECONDS >= next )); then
		regular=$result
		if CURL_HOME="$work/dns" reaches_runner; then
			export CURL_HOME="$work/dns"
			echo 'Reached the test runner using Cloudflare DNS.'
			break
		fi
		echo "Waiting for HTTPS ($((SECONDS - started)) s). System DNS: $regular. Cloudflare DNS: $result."
		next=$((SECONDS + 30))
	fi
	if (( SECONDS - started >= 1800 )); then
		echo '::error::The temporary HTTPS route did not reach the test runner within 30 minutes.'
		exit 1
	fi
	sleep 5
done
kill "$probe"
wait "$probe" || true
probe=
echo "Verified the temporary HTTPS route after $((SECONDS - started)) s."
.github/scripts/from-afar.sh "$program" "$address"
