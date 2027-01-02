"""Exercise a local Pro request using a new iPhone simulator, XCUITest and a real CLI.

Run after cargo build -p aixlarity, npm ci in cloud and flutter pub get
in mobile. Requires Xcode, Ruby xcodeproj, Flutter and an iPhone runtime.
Uses a fake account, no live billing, no provider credentials and a disposable
git repository. Removes this simulator only, including the test keychain.
"""

import argparse
import plistlib
import re
import shutil
import subprocess as sp
import time
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import UUID

from local_fixture import API, BINARY, ROOT, STAGED, fixture, link

RUNNER = "invalid.local.aixqa.Composer.xctrunner"


def preview_bundle():
    # Never touch the Xcode project, release archive or a real device.
    # A distinct ID also keeps Keychain entries apart in a shared simulator.
    folder = ROOT / "mobile/build/ios/iphonesimulator"
    app = folder / "Aixlarity Local.app"
    if app.exists():
        shutil.rmtree(app)
    shutil.copytree(folder / "Runner.app", app, symlinks=True)
    plist = app / "Info.plist"
    data = plistlib.loads(plist.read_bytes())
    data.update(
        CFBundleIdentifier="ai.aixlarity.mobile.localpreview",
        CFBundleDisplayName="Aixlarity Local",
        CFBundleName="Aixlarity Local",
    )
    plist.write_bytes(plistlib.dumps(data, fmt=plistlib.FMT_BINARY))
    sp.run(["codesign", "--force", "--sign", "-", app], check=True)
    sp.run(["codesign", "--verify", "--strict", app], check=True)
    return app


def sim(*args):
    return sp.check_output(["xcrun", "simctl", *args], text=True).strip()


@contextmanager
def phone(device, folder):
    uuid = str(UUID(sim("create", "Aixlarity isolated QA", device))).upper()
    try:
        sim("boot", uuid)
        sim("bootstatus", uuid, "-b")
        sim("ui", uuid, "appearance", "light")
        if STAGED:
            archive = STAGED / "Aixlarity-Local-iOS-Simulator.zip"
            sp.run(["ditto", "-x", "-k", archive, folder], check=True)
            app = Path(folder) / "Aixlarity Local.app"
            sp.run(["codesign", "--verify", "--strict", app], check=True)
            info = plistlib.loads((app / "Info.plist").read_bytes())
            assert info["CFBundleIdentifier"] == "ai.aixlarity.mobile.localpreview"
        else:
            app = preview_bundle()
        sim("install", uuid, app)
        yield uuid
    finally:
        sp.run(["xcrun", "simctl", "shutdown", uuid], check=False)
        sim("delete", uuid)


def xctests(uuid, work, output, cases, pairing=False):
    # Keep the raw xcresult for the signed-in run only inside the disposable
    # directory. XCTest can capture its failure screen, including a test code.
    args = [
        "xcodebuild",
        "-quiet",
        "-project",
        "AixQA.xcodeproj",
        "-scheme",
        "QA",
        "-destination",
        f"platform=iOS Simulator,id={uuid}",
        "-parallel-testing-enabled",
        "NO",
        "-derivedDataPath",
        work / "derived",
        "-resultBundlePath",
        output,
        "test",
    ]
    args.extend("-only-testing:Composer/ComposerTests/" + case for case in cases)
    log = work / "log"

    def finish(marker=None):
        # Read just the stage number, even while a desktop link is active.
        # XCTest diagnostics and screenshots from a paired test are private.
        step = None
        until = time.monotonic() + 240
        while marker and run.poll() is None and time.monotonic() < until:
            try:
                now = marker.read_text()
            except FileNotFoundError:
                now = ""
            if step != now and now.isnumeric():
                step = now
                print("iOS paired step", step, flush=True)
            time.sleep(0.4)
        rc = run.wait(timeout=1 if marker else 200)
        if rc:
            safe = re.findall(
                r'FlowFailure\.missing\("([a-zA-Z ,:]+)"\)|Flow.swift:(\d+)',
                log.read_text(),
            )
            result = sp.run(
                [
                    "xcrun",
                    "xcresulttool",
                    "get",
                    "test-results",
                    "summary",
                    "--path",
                    output,
                ],
                capture_output=True,
                check=False,
                text=True,
            )
            steps = re.findall(
                r"missing\W+([a-zA-Z ,:]+)|Flow.swift:(\d+)", result.stdout
            )
            reasons = (
                "keyboard",
                "not hittable",
                "interrupt",
                "timeout",
                "timed out",
                "Failed to",
                "launch",
                "crash",
                "terminated",
                "fixture",
            )
            diagnostic = (result.stdout + log.read_text()).lower()
            print(
                "Failed test step(s):",
                (safe + steps)[-5:],
                [key for key in reasons if key.lower() in diagnostic],
                flush=True,
            )
            raise RuntimeError("XCUITest failed")

    with log.open("w") as stdout:
        run = sp.Popen(args, cwd=work, stdout=stdout, stderr=sp.STDOUT)
        try:
            if pairing:
                until = time.monotonic() + 160
                step = None
                while run.poll() is None and time.monotonic() < until:
                    result = sp.run(
                        ["xcrun", "simctl", "get_app_container", uuid, RUNNER, "data"],
                        capture_output=True,
                        check=False,
                        text=True,
                    )
                    pair = Path(result.stdout.strip()) / "tmp/qa-pair"
                    marker = pair.with_name("qa-stage")
                    if result.returncode == 0 and marker.is_file():
                        now = marker.read_text()
                        if step != now and now.isnumeric():
                            step = now
                            print("iOS test line", step, flush=True)
                    if result.returncode == 0 and pair.is_file():
                        with link(work, pair):
                            finish(marker)
                        return
                    time.sleep(1)
                if run.poll() is not None:
                    finish()
                raise RuntimeError("Missing disposable test code")
            finish()
        finally:
            if run.poll() is None:
                run.terminate()
                run.wait(timeout=30)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--device", default="com.apple.CoreSimulator.SimDeviceType.iPhone-18-Pro"
    )
    parser.add_argument(
        "--screens",
        type=Path,
        help="Save two offline-only XCUITest result bundles here",
    )
    args = parser.parse_args()
    if not __debug__ or not BINARY.is_file():
        raise SystemExit("Use Python without -O and build the CLI first.")
    if not STAGED:
        sp.run(
            [
                "flutter",
                "build",
                "ios",
                "--simulator",
                "--debug",
                "--no-pub",
                "--dart-define=AIXLARITY_API=" + API,
            ],
            cwd=ROOT / "mobile",
            check=True,
        )
    with (
        TemporaryDirectory(prefix="aixlarity-qa-") as folder,
        fixture(),
        phone(args.device, folder) as uuid,
    ):
        work = Path(folder).resolve()
        for file in (Path(__file__).resolve().parent / "ios").iterdir():
            if file.suffix in {".swift", ".rb"}:
                shutil.copy(file, work)
        sp.run(["ruby", "make.rb"], cwd=work, check=True)
        if args.screens:
            dest = args.screens.resolve()
            dest.mkdir(parents=True, exist_ok=True)
            for scheme, size, contrast in [
                ("light", "large", "disabled"),
                ("dark", "extra-extra-extra-large", "enabled"),
            ]:
                sim("ui", uuid, "appearance", scheme)
                sim("ui", uuid, "content_size", size)
                sim("ui", uuid, "increase_contrast", contrast)
                xctests(
                    uuid,
                    work,
                    dest / (scheme + ".xcresult"),
                    ["testEnglishLandscape", "testOfflineDraft"],
                )
            sim("ui", uuid, "content_size", "large")
        xctests(uuid, work, work / "temporary.xcresult", ["testSignedIn"], pairing=True)
    print("PASS · closed the isolated runtime and removed this simulator.")


if __name__ == "__main__":
    main()
