#!/bin/sh
# Use temporary, generated accounts and simulated quota readings throughout.
# Never replace the panels or their original evidence during a replay.
set -eu
cd "$(dirname "$0")/../.."
scorer=${SIMS_ROOT:-../sims}/scripts/score.py
out=$(mktemp -d "${TMPDIR:-/tmp}/aixlarity-replay.XXXXXXXX")
echo "$out"
ui=crates/aixlarity-cli/ui
base=83394d191014bbe147e6419af62945a11fd5ef5b
mkdir "$out/base"
git archive "$base" "$ui" > "$out/baseline.tar"
tar -xf "$out/baseline.tar" -C "$out/base"
python3 -B sims/scripts/run.py --product v025 --ui "$out/base/$ui" --output "$out/v025.jsonl"
failed=0
for panel in sims sims/lap sims/lap2 sims/holdout sims/confirm; do
    folder="$out/${panel##*/}"
    mkdir "$folder"
    python3 -B sims/scripts/run.py --panel "$panel/panel.json" --product current --output "$folder/current.jsonl"
    if [ "$panel" = sims ]; then
        cat "$out/v025.jsonl" "$folder/current.jsonl" > "$folder/results.jsonl"
    else
        cp "$folder/current.jsonl" "$folder/results.jsonl"
    fi
    if [ -f "$scorer" ]; then
        python3 -B "$scorer" run "$panel/rubric.json" "$panel/panel.json" "$folder/results.jsonl" --ours current --sensitivity > "$folder/grade.md"
    fi
    python3 -B - "$folder/current.jsonl" "$panel/panel.json" <<'PY' || failed=1
import json, sys
from pathlib import Path
observed = list(map(json.loads, Path(sys.argv[1]).read_text().splitlines()))
expected = json.loads(Path(sys.argv[2]).read_text())["people"]
bad = [(r["person"], r["flags"], r["note"]) for r in observed if not r["done"] or r["flags"]]
if bad or sorted(p["id"] for p in expected) != sorted(r["person"] for r in observed):
    raise SystemExit(f"Missing or failed cases in {sys.argv[1]}: {bad}")
PY
done
# The fixed trial enters a touch screen with Tab. Replay the documented
# reverse path separately. Keep the same inputs, scoring, and step costs.
panel=sims/confirm
entry=$out/confirm/reverse-entry
mkdir "$entry"
python3 -B sims/scripts/run.py --panel "$panel/panel.json" --product current --reverse-entry --output "$entry/results.jsonl"
if [ -f "$scorer" ]; then
    python3 -B "$scorer" run "$panel/rubric.json" "$panel/panel.json" "$entry/results.jsonl" --ours current --sensitivity > "$entry/grade.md"
fi
python3 -B - "$panel/panel.json" "$out/confirm/results.jsonl" "$entry/results.jsonl" <<'PY' || failed=1
import json, sys
from pathlib import Path

def read(file):
    rows = [json.loads(line) for line in Path(file).read_text().splitlines()]
    return {row["person"]: row for row in rows}

panel = json.loads(Path(sys.argv[1]).read_text())
before, after = map(read, sys.argv[2:])
if set(before) != set(after) or len(before) != len(panel["people"]):
    raise SystemExit("Incomplete Shift+Tab replay")
for person in panel["people"]:
    name = person["id"]
    entry = person["access"] == "keyboard" and person["goal"] == "api"
    a, b = before[name], after[name]
    if not b["done"] or b["flags"] or (a != b and not entry) or b["steps"] > a["steps"]:
        raise SystemExit(f"Unexpected Shift+Tab result for {name}: {b}")
    if entry:
        print(f"{name} Shift+Tab PASS {a['steps']} -> {b['steps']}")
PY
for engine in chromium webkit firefox; do
    python3 -B sims/scripts/resilience.py --engine "$engine" || failed=1
done
python3 -B sims/scripts/site.py --shots "$out"
python3 -B sims/scripts/screens.py "$out"
exit "$failed"
