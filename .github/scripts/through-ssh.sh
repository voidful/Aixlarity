#!/bin/sh
# Aixlarity works on one machine and is looked at from another, as the guide says:
#
#   .github/scripts/through-ssh.sh <aixlarity>
#
# Makes a key and a server for SSH, so only for machines that are thrown away.
set -eu
[ -n "${CI:-}" ] || { echo "This opens a way into this computer. Only for the CI." >&2; exit 2; }
aixlarity=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
place=$(mktemp -d)
trap 'kill $(cat "$place"/*.pid 2>/dev/null) 2>/dev/null || true; rm -rf "$place"' EXIT
command -v sshd >/dev/null || sudo apt-get install -y -qq openssh-server
ssh-keygen -q -t ed25519 -N '' -f "$place/host"
ssh-keygen -q -t ed25519 -N '' -f "$place/key"
cp "$place/key.pub" "$place/allowed"
: >"$place/settings"
chmod 700 "$place"
sudo mkdir -p /run/sshd
"$(command -v sshd)" -f "$place/settings" -p 2222 -h "$place/host" -o "AuthorizedKeysFile=$place/allowed" \
	-o "PidFile=$place/sshd.pid" -o StrictModes=no -o UsePAM=no -E "$place/sshd.log"
far() { ssh -q -i "$place/key" -p 2222 -o StrictHostKeyChecking=accept-new -o "UserKnownHostsFile=$place/known" "$@"; }

# On the machine far away: no terminal stays open, and the link is printed there.
far localhost "cd $(mktemp -d) && $aixlarity ui --background --no-open" | tee "$place/said"
port=$(sed -n 's/.*127\.0\.0\.1:\([0-9]*\).*/\1/p' "$place/said" | head -n 1)
code=$(sed -n 's/.*#enter=\([^ ]*\).*/\1/p' "$place/said" | head -n 1)
[ -n "$port" ] && [ -n "$code" ]
# On the machine where the user sits, under a port that is surely another one.
far -f -N -L "4800:127.0.0.1:$port" localhost
curl -fsS --retry 10 --retry-delay 1 --retry-connrefused http://127.0.0.1:4800/ | grep -q Aixlarity
echo "The page is here, from port $port over there."
far localhost "$aixlarity ui --stop"
