#!/bin/sh
# Lets pretend agents work on a clone of a project, sends the result back as a branch,
# and looks whether it arrived. For real forges, which the tests next to the code only
# imitate:
#
#   .github/scripts/send-result.sh <aixlarity> <address to clone> <part of the link> [issue]
#
# It says `branch=…` and `page=…`.
set -eu
aixlarity=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
place=$(mktemp -d)
trap 'rm -rf "$place"' EXIT
git clone -q "$2" "$place/project"
cd "$place/project"
git config user.name "Aixlarity's own test"
git config user.email test@example.invalid
cat >"$place/goal.json" <<'GOAL'
{
  "title": "Two notes", "executor": "fake",
  "tickets": [
    {"id": "one", "title": "First note", "instructions": "write notes/one.md one",
     "mandate": {"write": ["notes/one.md"]}, "checks": [{"name": "there", "run": "grep -q one notes/one.md"}]},
    {"id": "two", "title": "Second note", "instructions": "write notes/two.md two", "depends_on": ["one"],
     "mandate": {"write": ["notes/two.md"]}, "checks": [{"name": "both", "run": "test -f notes/one.md && grep -q two notes/two.md"}]}
  ]
}
GOAL
"$aixlarity" trust set trusted "$PWD"
[ -z "${4:-}" ] || "$aixlarity" goal issue "$4"
"$aixlarity" goal run --yes "$place/goal.json"
"$aixlarity" goal push | tee "$place/said"
branch=$(sed -n 's/^Sent as the branch \(.*\)\. Nothing is merged\.$/\1/p' "$place/said")
# At once, so that it can be taken away again whatever comes next.
echo "branch=$branch"
page=$(sed -n 's/^To open a pull request: //p' "$place/said")
git ls-remote --exit-code origin "refs/heads/$branch"
git fetch -q origin "$branch"
[ "$(git show FETCH_HEAD:notes/two.md)" = two ]
[ -z "$(git status --porcelain)" ] || { echo "the project itself was changed" >&2; exit 1; }
case $page in *"$3"*) ;; *) echo "the link should contain $3: $page" >&2; exit 1 ;; esac
echo "page=$page"
