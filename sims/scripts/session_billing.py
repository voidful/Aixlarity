"""Two windows sharing one local key ring. No account, real key or provider call.

The fixture only creates an unstarted plan. It changes the cap while still in
draft and checks that stale edits and deletion cannot use another window's key.
"""

import argparse
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "experiments/desktop"))
from automatic import App, workspace  # noqa: E402

SPEC = {
    "title": "A page for printing",
    "executor": "openai",
    "limits": {"funding": "api", "budget_usd": 3},
    "tickets": [{
        "id": "print",
        "title": "Add a print stylesheet",
        "instructions": "Add a print stylesheet for the recipe.",
        "mandate": {"write": ["print.css"]},
        "checks": [{"name": "sheet", "run": "test -s print.css"}],
    }],
}


def stale(action):
    try:
        action()
    except ValueError as error:
        if "API key changed" not in str(error):
            raise
        return True
    return False


def check(app):
    # Commands use the revision actually seen by that tab.
    api = {"executor": "openai", "funding": "api"}
    first = app.call("goals/executors", funding="api")["key_revision"]
    goal = app.call("goals/create", json=json.dumps(SPEC))["goal"]
    assert goal["mode"] == "draft" and goal["funding"] == "api"
    assert not goal["running"]
    one = "fixture-a-not-a-working-key"
    two = "fixture-b-not-a-working-key"
    stored = app.call("goals/key", **api, key=one, key_revision=first, key_use="work")
    revision = stored["key_revision"]
    assert revision > first and one not in json.dumps(stored)
    yield "work_marked", stored.get("key_uses", {}).get("openai") == "work"
    client = app.call("goals/executors", funding="client")
    yield "client_private", not client.get("key_uses") and one not in json.dumps(client)
    yield "stale_budget", stale(lambda: app.call(
        "goals/command", goal=goal["id"], key_revision=first, command={"do": "budget", "usd": 6}))
    snapshot = app.call("goals/view", goal=goal["id"])["goal"]
    yield "unchanged_cap", snapshot["budget_usd"] == 3 and not snapshot["running"]
    yield "stale_replace", stale(lambda: app.call(
        "goals/key", **api, key=two, key_use="personal", key_revision=first))
    yield "stale_forget", stale(lambda: app.call(
        "goals/key", **api, key=None, key_revision=first))
    current = app.call("goals/executors", funding="api")
    yield "key_unchanged", current["key_revision"] == revision
    saved = app.call("goals/key", **api, key=two, key_revision=current["key_revision"],
                     key_use="personal")
    yield "replacement", saved.get("key_uses", {}).get("openai") == "personal"
    assert two not in json.dumps(saved)
    updated = app.call("goals/command", goal=goal["id"], key_revision=saved["key_revision"],
                       command={"do": "budget", "usd": 5})["goal"]
    yield "current_cap", updated["budget_usd"] == 5 and not updated["running"]
    yield "no_journal_metadata", "key_use" not in json.dumps(updated) and "personal" not in json.dumps(updated)
    cleared = app.call("goals/key", **api, key=None, key_revision=saved["key_revision"])
    yield "forgotten", not cleared.get("key_uses") and not next(
        a for a in cleared["executors"] if a["id"] == "openai")["has_key"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    with TemporaryDirectory() as root:
        binary = args.binary.resolve()
        project, env = workspace(Path(root).resolve(), binary, 1)
        local = App(binary, project, env)
        try:
            observed = dict(check(local))
        finally:
            local.close()
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "billing.json").write_text(json.dumps(observed, indent=2) + "\n")
    print(observed)
    raise SystemExit(0 if all(observed.values()) else 1)
