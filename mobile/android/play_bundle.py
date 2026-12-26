"""Create an upload key once, or sign and validate this app's release bundle.

Run in mobile/ with Python 3.10+, JDK 17+ and bundletool on PATH.
For a standalone bundletool jar, set BUNDLETOOL_JAR to its absolute path.

    python3 android/play_bundle.py init   # only for a new Play app
    flutter build appbundle --release
    python3 android/play_bundle.py sign

Back up the entire private directory in encrypted storage. On a new computer,
restore it instead of running init. Keep the private files out of the repo,
Gradle and all distribution archives. This script never contacts Play.
"""

import argparse
import os
import re
import secrets
import stat
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

APP = "ai.aixlarity.mobile"
MOBILE = Path(__file__).resolve().parents[1]
PRIVATE = Path.home() / ".config" / "aixlarity" / APP
KEY = PRIVATE / "upload.p12"
PASSWORD = PRIVATE / "upload.pass"
ALIAS = "aixlarity-upload"
STORE = ["-keystore", KEY, "-storetype", "PKCS12", "-storepass:file", PASSWORD]
ANDROID = "{http://schemas.android.com/apk/res/android}"


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def check_private(path, directory=False):
    info = path.lstat()
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    mode = 0o700 if directory else 0o600
    require(
        kind(info.st_mode) and info.st_uid == os.getuid() and stat.S_IMODE(info.st_mode) == mode,
        f"Expected a private, user-owned {mode:o} path without symlinks at {path}",
    )


def initialize():
    # Never replace an upload identity on a routine release or a failed restore.
    require(
        not PRIVATE.exists(), f"Already present at {PRIVATE}. Restore the original key if incomplete."
    )
    PRIVATE.mkdir(parents=True, mode=0o700)
    check_private(PRIVATE, directory=True)
    with PASSWORD.open("x", encoding="ascii") as target:
        target.write(secrets.token_urlsafe(48) + "\n")
    check_private(PASSWORD)
    subprocess.run(
        [
            "keytool",
            "-genkeypair",
            *STORE,
            "-alias",
            ALIAS,
            "-dname",
            f"CN={APP}",
            "-keyalg",
            "RSA",
            "-keysize",
            "3072",
            "-sigalg",
            "SHA256withRSA",
            "-validity",
            "10000",
        ],
        check=True,
    )
    check_private(KEY)
    print(f"Back up the private directory securely before first upload: {PRIVATE}")


def sign():
    check_private(PRIVATE, directory=True)
    for path in (KEY, PASSWORD):
        check_private(path)
    require(not os.getenv("AIXLARITY_PREVIEW_APK"), "Unset AIXLARITY_PREVIEW_APK for Play builds.")
    jar = os.getenv("BUNDLETOOL_JAR")
    tool = ["java", "-jar", jar] if jar else ["bundletool"]
    bundle = MOBILE / "build/app/outputs/bundle/release/app-release.aab"
    require(bundle.is_file(), "Build an unsigned release AAB first.")
    with zipfile.ZipFile(bundle) as archive:
        for name in archive.namelist():
            require(
                not re.match(r"(?i)^META-INF/([^/]+\.(SF|RSA|DSA|EC)|SIG-[^/]+)$", name),
                "Already signed. Rebuild without preview or Gradle signing.",
            )
    raw = subprocess.check_output([*tool, "dump", "manifest", f"--bundle={bundle}", "--module=base"])
    manifest = ET.fromstring(raw)
    require(manifest.get("package") == APP, "Unexpected application ID.")
    app = manifest.find("application")
    require(app is not None and app.get(ANDROID + "debuggable", "false") == "false", "Debug app.")
    version = manifest.get(ANDROID + "versionName", "")
    code = manifest.get(ANDROID + "versionCode", "")
    require(re.fullmatch(r"\d+\.\d+\.\d+", version) and code.isdecimal(), "Unexpected app version.")
    spec = (MOBILE / "pubspec.yaml").read_text(encoding="utf-8").splitlines()
    require(f"version: {version}+{code}" in spec, "AAB does not match pubspec.yaml. Rebuild first.")
    output = MOBILE.parent / "dist" / f"store-{version}"
    output.mkdir(parents=True, exist_ok=True)
    destination = output / f"Aixlarity-{version}-{code}.aab"
    # Keep passwords out of arguments, environment variables and Gradle caches.
    # Validate before publishing a file, even when rebuilding the same version.
    with tempfile.TemporaryDirectory(dir=output) as scratch:
        signed = Path(scratch) / destination.name
        subprocess.run(
            ["jarsigner", *STORE, "-signedjar", signed, "-sigalg", "SHA256withRSA", bundle, ALIAS],
            check=True,
        )
        subprocess.run(["jarsigner", "-verify", "-strict", *STORE, signed, ALIAS], check=True)
        subprocess.run([*tool, "validate", f"--bundle={signed}"], check=True)
        signed.replace(destination)
    print(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("action", choices=["init", "sign"])
    args = parser.parse_args()
    os.umask(0o077)
    require(not PRIVATE.resolve().is_relative_to(MOBILE.parent), "Keep the key outside the repository.")
    if args.action == "init":
        initialize()
    else:
        sign()
