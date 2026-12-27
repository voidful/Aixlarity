"""Render the older editor's Linux templates. Never run a hook on the host's /usr."""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile
from xml.etree import ElementTree


ide = Path(__file__).resolve().parents[2] / "aixlarity-ide"
source = ide / "resources/linux"
product = json.loads((ide / "product.json").read_text(encoding="utf-8"))
name = product["applicationName"]
labels = {
    "NAME": name, "APPNAME": name, "ICON": product["linuxIconName"],
    "NAME_LONG": product["nameLong"], "NAME_SHORT": product["nameShort"],
    "PRODNAME": product["nameLong"], "URLPROTOCOL": product["urlProtocol"],
    "EXEC": f"/usr/share/{name}/{name}", "LICENSE": product["licenseName"],
}


def render(file):
    text = (source / file).read_text(encoding="utf-8")
    for key, value in labels.items():
        text = text.replace(f"@@{key}@@", value)
    assert "@@" not in text, file
    return text


def menu(temp):
    for file in ["code.desktop", "code-url-handler.desktop"]:
        path = temp / file.replace("code", name, 1)
        path.write_text(render(file), encoding="utf-8")
        if shutil.which("desktop-file-validate"):
            subprocess.run(["desktop-file-validate", path], check=True)
    app = ElementTree.fromstring(render("code.appdata.xml"))
    assert app.findtext("url") == "https://aixlarity.com/"
    key = "{http://www.w3.org/XML/1998/namespace}lang"
    assert app.findall("summary")[1].get(key) == "zh-TW"
    assert [p.get(key) for p in app.findall("description/p")] == [None, "zh-TW", None, "zh-TW"]
    mime = ElementTree.fromstring(render("code-workspace.xml"))
    assert any(e.get(key) == "zh-Hant-TW" and e.text == product["nameLong"] + " 工作區" for e in mime.iter())


def helper(path, script):
    path.write_text("#!/bin/sh\n" + script + "\n", encoding="utf-8")
    path.chmod(0o700)


def check(temp):
    menu(temp)
    # Expose only temporary targets, basic file tools and stand-ins for system
    # menu updates. A regression must not register an editor or change apt.
    tools = temp / "commands"
    tools.mkdir()
    for cmd in ["ln", "rm", "readlink", "tr", "dirname", "grep"]:
        tool = shutil.which("gln" if cmd == "ln" and shutil.which("gln") else cmd)
        (tools / cmd).symlink_to(tool)
    for cmd in ["update-alternatives", "update-desktop-database", "update-mime-database"]:
        helper(tools / cmd, "exit 0")
    helper(tools / "id", 'echo "$TEST_UID"')
    launcher = temp / "usr/bin" / name
    launcher.parent.mkdir(parents=True)
    editor = temp / "usr/share" / name / "bin" / name
    editor.parent.mkdir(parents=True)
    helper(editor, "exit 0")

    def run(text, *args, lang="zh-TW", uid="1000", answer="", code=0):
        env = {"HOME": str(temp), "PATH": str(tools), "TEST_UID": uid, "FIXTURE": str(temp),
               "AIXLARITY_LANG": lang, "LANG": "C", "CAN_LAUNCH_AS_ROOT": "1"}
        result = subprocess.run(
            ["/bin/sh" if "env sh\n" in text else "/bin/bash", "-c", text, str(editor), *args],
            cwd=temp, env=env,
            input=answer, capture_output=True, text=True, timeout=8,
        )
        assert result.returncode == code, (result.returncode, result.stderr)
        return result.stderr

    def hook(stage):
        body = render(f"debian/{stage}.template")
        for term in ("/etc/", "apt-config", "vscode.sources", "keyrings", "debconf", "add-microsoft-repo"):
            assert term not in body
        return body.replace("/usr/", "${FIXTURE}/usr/")

    install, remove = hook("postinst"), hook("postrm")
    run(install, "configure")
    run(install, "configure")
    assert launcher.is_symlink() and launcher.resolve() == editor
    run(remove, "remove")
    assert not os.path.lexists(launcher)
    for link in (False, True):
        if link:
            launcher.symlink_to(temp / "another-program")
        else:
            launcher.write_text("desktop")
        assert "現有檔案未變更" in run(install, "configure", code=1)
        assert "unchanged" in run(install, "configure", lang="en", code=1)
        run(remove, "purge")
        if link:
            assert os.readlink(launcher) == str(temp / "another-program")
        else:
            assert launcher.read_text() == "desktop"
        launcher.unlink()

    # Simulate the OS and uid rather than needing WSL or elevated privileges.
    version = temp / "version"
    version.write_text("Microsoft WSL")
    script = render("bin/code.sh").replace("/proc/version", '"./version"')
    helper(editor.parent.parent / name, 'echo "started" >&2')
    for lang, question, declined in [("zh-TW", "按 Enter 取消", "一般使用者帳號"),
                                      ("en", "Start the Linux edition", "regular user account")]:
        aborted = run(script, lang=lang, answer="\n", code=1)
        assert question in aborted and "started" not in aborted
        assert "started" in run(script, lang=lang, answer="y\n")
        refused = run(script, lang=lang, uid="0", answer="y\n", code=1)
        assert declined in refused and "started" not in refused
    print("Linux editor menu, launch prompts, installation and removal verified in a temporary folder.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="aix-editor-") as folder:
        check(Path(folder).resolve())
