"""A failed replay must not put a desktop login link into a shared report."""
import io
import json
import unittest
from contextlib import redirect_stdout
from unittest.mock import Mock, patch

import collaboration_500 as trials
from panel import PlaywrightTimeout


class DiagnosticsTest(unittest.TestCase):
    def test_only_local_check_and_error_count_leave_the_browser(self):
        link = "http://127.0.0.1:1234/#enter=example&project=/tmp/private"
        for error in (PlaywrightTimeout, AssertionError, OSError, trials.Error):
            with self.subTest(error=error.__name__):
                output = io.StringIO()
                helper = Mock()
                helper.stdout.readline.return_value = json.dumps({"link": link})

                def fail(replay, url, locale):
                    replay.errors.append("private page text")
                    raise error(f"failure opening {url}\nCall log: private page text")

                with (
                    patch.object(trials, "project", return_value=("project", Mock(), None)),
                    patch.object(trials, "local_service", return_value=helper),
                    patch.object(trials.Replay, "begin", fail),
                    redirect_stdout(output),
                ):
                    row, = trials.cohort(Mock(), "binary", 0, [14], False)
                self.assertFalse(row["passed"])
                self.assertEqual(row["page_errors"], 1)
                self.assertRegex(row["reason"], r" at collaboration_500\.py:\d+$")
                both = json.dumps(row) + output.getvalue()
                self.assertNotRegex(both, r"enter=|private|/tmp/|127\.0\.0\.1|Call log")


if __name__ == "__main__":
    unittest.main()
