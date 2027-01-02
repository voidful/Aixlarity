"""Run the debug preview on a new, headless Android emulator only.

Use an installed system image. Never use a default device, a real subscription
or a pre-existing AVD. Only the test Worker and desktop see pairing data.
"""

import argparse
import os
import re
import shutil
import socket
import subprocess as sp
import time
import xml.etree.ElementTree as XML
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import uuid4

from local_fixture import API, BINARY, ROOT, STAGED, fixture, link

PACKAGE = "ai.aixlarity.mobile.localpreview"
ACTIVITY = f"{PACKAGE}/ai.aixlarity.mobile.MainActivity"
APK = (
    STAGED / "Aixlarity-Local-Android.apk"
    if STAGED
    else ROOT / "mobile/build/app/outputs/flutter-apk/app-debug.apk"
)


class Device:
    def __init__(self, adb, port, avd):
        self.command = [adb, "-s", f"emulator-{port}"]
        self.avd = avd

    def adb(self, *args, timeout=20):
        return sp.check_output(
            [*self.command, *map(str, args)], timeout=timeout, stderr=sp.DEVNULL
        )

    def check(self):
        name = self.adb("emu", "avd", "name").decode().splitlines()[0]
        if name != self.avd:
            raise RuntimeError("Unexpected device")

    def shell(self, *args):
        return self.adb("shell", *args)

    def launch(self):
        self.check()
        self.shell("am", "start", "-W", "-n", ACTIVITY)

    def nodes(self):
        # Parse in memory only. Never log an XML tree or an accessibility
        # label because account and pairing screens display private values.
        for _ in range(4):
            dump = self.adb("exec-out", "uiautomator", "dump", "/dev/tty")
            if b"<hierarchy" in dump and b"</hierarchy>" in dump:
                body = dump[
                    dump.index(b"<hierarchy") : dump.rindex(b"</hierarchy>") + 12
                ]
                return [
                    node
                    for node in XML.fromstring(body).iter("node")
                    if node.get("package") == PACKAGE
                ]
            time.sleep(0.5)
        raise RuntimeError("UI not ready")

    def labels(self):
        return [n.get("text") or n.get("content-desc") or "" for n in self.nodes()]

    def tap(self, key, scroll=False):
        for step in range(6):
            for n in self.nodes():
                text = n.get("text") or n.get("content-desc") or ""
                if key not in text and n.get("class") != key:
                    continue
                if n.get("clickable") == "true" and n.get("enabled") == "true":
                    l, t, r, b = map(int, re.findall(r"\d+", n.get("bounds")))
                    self.shell("input", "tap", (l + r) // 2, (t + b) // 2)
                    print("Tapped", key, flush=True)
                    time.sleep(0.65)
                    return
            if scroll and step in [1, 3]:
                self.scroll()
            time.sleep(0.5)
        raise RuntimeError("Missing action " + key)

    def wait(self, key):
        for _ in range(12):
            if any(key in s for s in self.labels()):
                return
            time.sleep(0.5)
        raise RuntimeError("Missing status " + key)

    def scroll(self):
        self.shell("input", "swipe", 508, 1730, 508, 750, 310)
        time.sleep(0.7)

    def screenshot(self, folder, name):
        if folder:
            folder.mkdir(parents=True, exist_ok=True)
            (folder / f"{name}.png").write_bytes(
                self.adb("exec-out", "screencap", "-p")
            )


def free_port():
    for port in range(5580, 5680, 2):
        with socket.socket() as a, socket.socket() as b:
            try:
                a.bind(("127.0.0.1", port))
                b.bind(("127.0.0.1", port + 1))
                return port
            except OSError:
                continue
    raise RuntimeError("No free port for the isolated emulator")


@contextmanager
def phone(root, sdk, image, adb):
    home = root / "avds"
    home.mkdir()
    env = {
        **os.environ,
        "ANDROID_AVD_HOME": str(home),
        "ANDROID_USER_HOME": str(root / "android"),
        "ANDROID_HOME": str(sdk),
        "ANDROID_SDK_ROOT": str(sdk),
    }
    avd = "AixQA" + uuid4().hex[:10]
    package = "system-images;" + image
    manager = sdk / "cmdline-tools/latest/bin/avdmanager"
    if (
        not manager.is_file()
        or not (
            sdk / "system-images" / image.replace(";", "/") / "system.img"
        ).is_file()
    ):
        raise SystemExit(
            "Point --sdk to an Android SDK with cmdline-tools/latest and the installed test image."
        )
    sp.run(
        [manager, "create", "avd", "-n", avd, "-k", package, "-d", "pixel_7"],
        input=b"no\n",
        env=env,
        check=True,
        timeout=90,
        stdout=sp.DEVNULL,
    )
    port = free_port()
    device = Device(adb, port, avd)
    emulator = sp.Popen(
        [
            sdk / "emulator/emulator",
            "-avd",
            avd,
            "-port",
            str(port),
            "-no-window",
            "-no-audio",
            "-no-boot-anim",
            "-no-snapshot",
            "-gpu",
            "swiftshader",
            "-no-metrics",
        ],
        env=env,
        stdout=sp.DEVNULL,
        stderr=sp.DEVNULL,
    )
    ready = False
    try:
        until = time.monotonic() + 155
        while time.monotonic() < until:
            if emulator.poll() is not None:
                raise RuntimeError("AVD stopped")
            try:
                if device.shell("getprop", "sys.boot_completed").strip() == b"1":
                    device.check()
                    ready = True
                    break
            except sp.CalledProcessError:
                pass
            time.sleep(1)
        if not ready:
            raise RuntimeError("AVD failed to boot")
        device.adb("reverse", "tcp:61979", "tcp:61979")
        device.adb("install", APK, timeout=140)
        assert PACKAGE.encode() in device.shell("pm", "list", "packages", PACKAGE)
        device.launch()
        yield device
    finally:
        if ready and emulator.poll() is None:
            try:
                device.check()
                device.adb("reverse", "--remove", "tcp:61979")
                device.adb("emu", "kill")
            except (sp.SubprocessError, RuntimeError):
                # Stop only the process we started if its console died.
                emulator.terminate()
        if not ready and emulator.poll() is None:
            emulator.terminate()
        try:
            emulator.wait(timeout=24)
        except sp.TimeoutExpired:
            emulator.kill()
            emulator.wait(timeout=10)


def flow(d, work, screens):
    d.wait("Sign up free")
    d.tap("繁體中文")
    d.wait("免費註冊或登入")
    d.screenshot(screens, "home")
    d.tap("免費註冊或登入")
    d.tap("建立免費帳號")
    d.tap("顯示")
    d.tap("我已將復原碼", scroll=True)
    d.tap("開始使用", scroll=True)
    d.tap("裝置")
    d.tap("連結電腦")
    d.wait("允許交辦")
    account = next(s for s in d.labels() if re.fullmatch(r"#[\da-fA-F-]{36}", s))
    d.tap("允許交辦")
    d.tap("用終端機配對")
    d.wait('aixlarity mobile --allow-goals --server "' + API + '"')
    code = None
    for _ in range(3):
        code = next(
            (s for s in d.labels() if re.fullmatch(r"[A-Z2-9]{10}[.][\w-]{22}", s)),
            None,
        )
        if code:
            break
        d.scroll()
    if not code:
        raise RuntimeError("Missing disposable pairing code")
    token = work / "qa-pair"
    token.write_text(account + "\n" + code)
    del code, account
    with link(work, token):
        d.wait("Aixlarity Mac")
        d.tap("總覽")
        d.tap("android.widget.EditText")
        d.shell("input", "text", "Add%stests")
        d.wait("Add tests")
        d.screenshot(screens, "compose")
        d.tap("交辦")
        d.wait("已全部整合，待套用")
        d.wait("工作量已用")
        if any("USD" in label for label in d.labels()):
            raise RuntimeError("Client-only project showed a dollar amount")
        d.screenshot(screens, "done")
        d.shell("am", "force-stop", PACKAGE)
        d.launch()
        d.wait("Aixlarity Mac")
        d.tap("android.widget.EditText")
        # The phone itself must recognize the instruction before any relay call.
        d.shell("input", "text", "Wait%suntil%sI%ssay%sgo")
        d.wait("Wait until I say go")
        d.tap("規劃")
        d.wait("計畫已備妥")
        d.wait("請在電腦確認計畫")
        d.wait("等你處理 1")
        d.screenshot(screens, "review")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--sdk", type=Path, default=Path(os.environ.get("ANDROID_HOME", "."))
    )
    parser.add_argument("--adb", default=shutil.which("adb"))
    parser.add_argument("--image", default="android-35;default;arm64-v8a")
    parser.add_argument("--screens", type=Path)
    parser.add_argument("--no-build", action="store_true")
    args = parser.parse_args()
    if not __debug__ or not BINARY.is_file():
        raise SystemExit("Use Python without -O and build the CLI first.")
    if not (args.no_build or STAGED):
        sp.run(
            [
                "flutter",
                "build",
                "apk",
                "--debug",
                "--no-pub",
                "--dart-define=AIXLARITY_API=" + API,
            ],
            cwd=ROOT / "mobile",
            env={**os.environ, "AIXLARITY_LOCAL_PREVIEW": "1"},
            check=True,
        )
    with TemporaryDirectory(prefix="aixlarity-qa-") as tmp, fixture():
        root = Path(tmp).resolve()
        with phone(
            root,
            args.sdk.resolve(),
            args.image,
            args.adb or args.sdk / "platform-tools/adb",
        ) as device:
            flow(device, root, args.screens)
    print("PASS · removed the isolated Android emulator and local runtime.")
