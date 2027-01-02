"""Failure cases for the evidence collector. No processes or network."""
import json
import tempfile
import unittest
from pathlib import Path

from flows import FLOWS
from evidence import APPLY, BROWSERS, KEYS, observe, save_summary
from verify import artifacts, audit, choose, command, inspect, registered_sources, stamp


class Evidence(unittest.TestCase):
    def test_real_routes_have_owners_and_scripts(self):
        self.assertEqual(inspect(), [])
        related = choose([], ["crates/aixlarity-cli/ui/planning.js"])
        self.assertEqual(set(related), {"quota", "consent", "site"})
        self.assertEqual(choose(["keys", "keys"], []), ["keys"])
        self.assertRaises(ValueError, choose, ["keys"], ["unknown/path"])
        self.assertRaises(ValueError, choose, ["missing"], [])

    def test_an_exit_status_or_an_empty_result_cannot_prove_the_outcome(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            for name in FLOWS:
                with self.subTest(name=name):
                    self.assertFalse(observe(name, out, ""))
            for file in ["verification", "history", "consent", "routing", "billing"]:
                (out / (file + ".json")).write_text("{}")
            for name in ["proof", "history", "consent", "quota", "keys"]:
                with self.subTest(name=name):
                    self.assertFalse(observe(name, out, "All tests passed!"))

    def test_even_a_full_count_can_hide_a_missing_client(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            rows = [dict(id=n, client=engine, ok=True, expected_run=n > 4, run=n > 4,
                         review_locked=n <= 4, calls=["plan", "work"] if n > 4 else ["plan"],
                         state="finished" if n > 4 else "draft")
                    for n in range(1, 7) for engine in ("rust", "chromium", "firefox", "webkit")]
            for expected in (True, False):
                (out/"consent.json").write_text(json.dumps(rows))
                self.assertEqual(observe("consent", out, ""), expected)
                rows[-1] = rows[0]

    def test_correct_counts_without_the_required_outcomes_are_not_evidence(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            (out/"billing.json").write_text(json.dumps({str(n): True for n in range(11)}))
            self.assertFalse(observe("keys", out, ""))
            rows = [dict(id=n, client=engine, ok=True, expected_run=False, run=False,
                         review_locked=True, calls=["plan"], state="draft")
                    for n in range(1, 7) for engine in ("rust", "chromium", "firefox", "webkit")]
            (out/"consent.json").write_text(json.dumps(rows))
            self.assertFalse(observe("consent", out, ""))
            for engine in ("chromium", "firefox", "webkit"):
                for mode in ("review", "auto"):
                    folder = out/f"{engine}-{mode}"
                    folder.mkdir()
                    (folder/"observed.json").write_text('{"persisted":1,"mixed":true}')
            self.assertFalse(observe("apply", out, ""))
            self.assertFalse(observe("start", out, "\n".join(
                f"{mode} ['plan', 'work'] finished" for mode in ("run", "scope", "refuse", "review"))))
            self.assertFalse(observe("handoff", out, '{"suite":"controls","n":60,"counts":{"pass":60}}'))

    def test_compare_requires_each_browser_locale_and_file_size(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            lines = [f"{engine} {locale} {width} {case} PASS"
                     for engine in BROWSERS for locale in ("zh-TW", "en-US")
                     for width in (320, 390, 1280) for case in ("compare", "large")
                     if case == "compare" or (locale, width) in {("zh-TW", 1280), ("en-US", 320)}]
            self.assertEqual(len(lines), 24)
            text = "\n".join([*lines, "private assertion text"])
            self.assertTrue(observe("compare", out, text))
            save_summary("compare", out, text)
            self.assertEqual(set((out/"summary.txt").read_text().splitlines()), set(lines))
            lines[-1] = lines[0]
            self.assertFalse(observe("compare", out, "\n".join(lines)))

    def test_apply_needs_early_and_reopen_evidence(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            for engine in BROWSERS:
                for mode in ("auto", "review"):
                    dest = out/f"{engine}-{mode}"
                    dest.mkdir()
                    (dest/"observed.json").write_text(json.dumps(APPLY))
                    for name in ("checking", "checked", "ready", "diff", "return", "reopen"):
                        (dest/f"{name}.png").write_bytes(b"fixture")
                    (dest/"early.json").write_text(json.dumps(dict(requests=0, calls=0, notices=1,
                                                                  preserved=True, focused=True)))
            self.assertTrue(observe("apply", out, ""))
            (dest/"reopen.png").unlink()
            self.assertFalse(observe("apply", out, ""))
            (dest/"reopen.png").write_bytes(b"fixture")
            for key, value in (("requests", 1), ("calls", 1), ("notices", 0), ("focused", False)):
                prior = json.loads((dest/"early.json").read_text())
                (dest/"early.json").write_text(json.dumps({**prior, key: value}))
                self.assertFalse(observe("apply", out, ""), key)
                (dest/"early.json").write_text(json.dumps(prior))

    def test_audit_rechecks_the_artifact_and_its_meaning_without_executing(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            dest = root / "keys"
            dest.mkdir()
            facts = dest / "billing.json"
            facts.write_text(json.dumps(dict.fromkeys(KEYS, True)))
            flow = dict(state="passed", exit=0, command=command("keys"), artifacts=artifacts(dest))
            record = dict(state="passed", sources=registered_sources(["keys"]), flows={"keys": flow})
            path = root / "receipt.json"
            path.write_text(json.dumps(record))
            self.assertRaises(ValueError, audit, root)
            record["binary"] = {"profile": "debug", "sha256": "0" * 64}
            path.write_text(json.dumps(record))
            self.assertEqual(audit(root), 1)
            facts.write_text("{}")
            self.assertRaises(ValueError, audit, root)
            flow["artifacts"] = artifacts(dest)
            path.write_text(json.dumps(record))
            self.assertRaises(ValueError, audit, root)
            facts.unlink()
            facts.symlink_to(path)
            self.assertRaises(ValueError, audit, root)
            record["flows"] = {"../keys": flow}
            path.write_text(json.dumps(record))
            self.assertRaises(ValueError, audit, root)

    def test_drift_depends_on_contents(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "example"
            f.write_text("first")
            earlier = stamp(f)
            f.touch()
            self.assertEqual(earlier, stamp(f))
            f.write_text("other")
            self.assertNotEqual(earlier, stamp(f))


if __name__ == "__main__":
    unittest.main()
