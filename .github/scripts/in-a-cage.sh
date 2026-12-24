#!/bin/sh
# Pretend agents whose checks run in cages, on a system that is new to us:
#
#   .github/scripts/in-a-cage.sh <aixlarity>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bwrap --unshare-all --ro-bind / / --dev /dev --proc /proc true
server=$(mktemp -d)
trap 'rm -rf "$server"' EXIT
git init -q --bare "$server/project.git"
git clone -q "$server/project.git" "$server/first" 2>/dev/null
echo hello >"$server/first/hello.txt"
git -C "$server/first" add .
git -C "$server/first" -c user.name=test -c user.email=test@example.invalid commit -qm first
git -C "$server/first" push -q origin HEAD
"$here/send-result.sh" "$1" "$server/project.git" ""
