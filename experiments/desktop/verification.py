"""Replay an unhelpful planner through the real runtime, without an AI account.

Only the model and the user's temporary project are fixtures. The planner,
scheduler, sandbox, checks, integration and evidence report are real.
"""
import argparse
import json
import threading
import time
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import uuid4

import automatic


PROOF = "grep -q hello guide.md"
CASES = {
    "no-check": ("true", False),
    "constant-success": ("exit 0", False),
    "prints-success": ("echo verified", False),
    "hides-failure": ("grep -q never guide.md || true", False),
    "tautology": ("test 1 = 1", False),
    "prints-line": ("printf 'verified\\n'", False),
    "comment": ("true; # check manually", False),
    "hides-with-print": ("grep -q absent guide.md || echo verified", False),
    "quoted-pattern": ("grep -q 'absent' guide.md || true # optional", False),
    "literal-operator": ("grep -Fq 'hello' guide.md # || true", True),
    "repair": ("true", True),
    "assert-content": (PROOF, True),
    "test-pipeline": ("cat guide.md | grep -q hello", True),
    "manual": (PROOF, True),
}


class Model(automatic.Model):
    def do_POST(self):
        ticket = self.server.ticket = automatic.TICKET.copy()
        fixed = self.server.case == "repair" and self.server.events
        ticket["checks"] = [{"name": "Read the note", "run": PROOF if fixed else self.server.script}]
        if self.server.case == "manual":
            ticket["look_at"] = ["Is the greeting easy to read?"]
        super().do_POST()


def check(binary, host, case, script, good):
    with TemporaryDirectory() as temp:
        folder, env = automatic.workspace(Path(temp).resolve(), binary, host.server_port)
        host.mode, host.script, host.events, host.case = "run", script, [], case
        app = automatic.App(binary, folder, env)
        try:
            goal = app.call(
                "goals/plan", text="Add a short greeting to guide.md.",
                executor="ollama", funding="client", workers=1, budget_usd=3,
                run=True, submission=str(uuid4()), quotas={"ollama": {"usd": 3, "workers": 1}},
            )["goal"]
            until = time.monotonic() + 90
            while time.monotonic() < until:
                time.sleep(.15)
                goal = app.call("goals/view", goal=goal["id"])["goal"]
                if not goal["running"] and host.events:
                    break
            assert not goal["running"] and "plan" in host.events
            assert not (folder / "guide.md").exists()
            assert (folder / "README.md").read_text() == "Sample project\n"
            report = app.call("goals/explain", goal=goal["id"])
            assert report["result_revision"] == goal["result_revision"] and not report["accepted"]
            totals = report["totals"]
            assert totals["manual"] == int(case == "manual")
            if good:
                expected = ["plan", "plan", "work"] if case == "repair" else ["plan", "work"]
                ok = host.events == expected and report["complete"] and totals["integrated"] == 1
            else:
                ok = (host.events == ["plan", "plan"] and not report["complete"]
                      and totals["integrated"] == 0 and goal["mode"] == "draft")
            return dict(case=case, calls=host.events, state=goal["state"], integrated=totals["integrated"],
                        executed=totals["executed"], cached=totals["cached"], manual=totals["manual"],
                        complete=report["complete"], ok=ok)
        finally:
            app.close()


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--binary", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    args = p.parse_args()
    rows = []
    with automatic.ThreadingHTTPServer(("127.0.0.1", 0), Model) as host:
        thread = threading.Thread(target=host.serve_forever, daemon=True)
        thread.start()
        try:
            for case, (script, good) in CASES.items():
                row = check(args.binary.resolve(), host, case, script, good)
                rows.append(row)
                print(case, row["calls"], row["ok"], flush=True)
        finally:
            host.shutdown()
            thread.join()
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "verification.json").write_text(json.dumps(rows, indent=2) + "\n")
    raise SystemExit(0 if all(r["ok"] for r in rows) else 1)
