"""Aixlarity feature map. Read-only unless --run is specified."""
import argparse
import hashlib
import json
import os
import shlex
import subprocess
import sys
import tempfile
from dataclasses import asdict
from datetime import datetime, timezone
from pathlib import Path

from evidence import observe, save_summary
from flows import FLOWS

ROOT = Path(__file__).resolve().parents[2]


def stamp(path):
    with path.open("rb") as f:
        digest = hashlib.sha256()
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
        return digest.hexdigest()


def inspect():
    problems = []
    for name, flow in FLOWS.items():
        if not all((flow.steps, flow.expected, flow.recovery, flow.sources)):
            problems.append(f"{name} 缺少操作步驟、預期結果、復原方法或原始碼")
        for path in (flow.script, *flow.sources):
            f = ROOT / path
            if not f.is_file() or not f.resolve().is_relative_to(ROOT):
                problems.append(f"{name} 找不到專案檔案 {path}")
    return problems


def choose(names, paths):
    selected = set(names)
    for path in paths:
        # Paths are lookup keys, never arguments to an executable.
        key = Path(path).as_posix()
        hits = {n for n, flow in FLOWS.items() if key in (*flow.sources, flow.script)}
        if not hits:
            raise ValueError(f"功能地圖尚未列出 {path}")
        selected.update(hits)
    if unknown := selected.difference(FLOWS):
        raise ValueError("找不到操作路徑 " + ", ".join(sorted(unknown)))
    return [n for n in FLOWS if not selected or n in selected]


def command(name, output="{out}", binary="{binary}"):
    flow = FLOWS[name]
    if name == "phone":
        return ["node", "tests/mobile.mjs"]
    return ["python3", "-B", flow.script,
            *(s.format(binary=binary, out=output) for s in flow.args)]


def registered_sources(names):
    files = {p for n in names for p in (*FLOWS[n].sources, FLOWS[n].script)}
    files.update(f"experiments/verification/{name}.py" for name in ("evidence", "flows", "verify"))
    return {path: stamp(ROOT / path) for path in sorted(files)}


def artifacts(dest):
    # Enumerate the real local directory rather than following any paths
    # supplied by an archived receipt.
    if not dest.is_dir() or dest.is_symlink():
        raise ValueError(f"找不到本機測試資料夾 {dest.name}")
    result = {}
    for f in sorted(dest.rglob("*")):
        if f.is_symlink():
            raise ValueError(f"驗證資料夾含有符號連結 {f.name}")
        if f.is_file():
            result[f.relative_to(dest).as_posix()] = stamp(f)
    return result


def audit(out):
    """Read-only. Detect missing files and drift, not forged signatures."""
    receipt = json.loads((out / "receipt.json").read_text(encoding="utf-8"))
    if not isinstance(receipt, dict) or receipt.get("state") != "passed":
        raise ValueError("這輪測試尚未通過。")
    records = receipt.get("flows")
    if not isinstance(records, dict) or not records or not records.keys() <= FLOWS.keys():
        raise ValueError("缺少操作紀錄或包含不明的操作路徑。")
    if receipt.get("changed"):
        raise ValueError("檔案在測試期間有變動。")
    if any("binary" in FLOWS[n].needs for n in records):
        binary = receipt.get("binary")
        if not isinstance(binary, dict) or binary.get("profile") not in ("debug", "release"):
            raise ValueError("缺少執行檔的建置紀錄。")
        digest = binary.get("sha256")
        if not isinstance(digest, str) or len(digest) != 64 or any(c not in "0123456789abcdef" for c in digest):
            raise ValueError("缺少執行檔的雜湊值。")
    if receipt.get("sources") != registered_sources(records):
        raise ValueError("原始碼或驗證程式已變更，請重跑受影響的項目。")
    for name, row in records.items():
        dest = out / name
        if (not isinstance(row, dict) or row.get("state") != "passed" or row.get("exit") != 0
                or row.get("command") != command(name) or row.get("artifacts") != artifacts(dest)):
            raise ValueError(f"{name} 的指令或測試檔案不符。")
        summary = dest / "summary.txt"
        log = summary.read_text(encoding="utf-8") if summary.is_file() else ""
        if not observe(name, dest, log):
            raise ValueError(f"{name} 的結果不足以確認操作成功。")
    return len(records)


def execute(names, out, release):
    # Each invocation gets a fresh destination. An interrupted run remains
    # incomplete, and an earlier success cannot supply this run's artifacts.
    if out is None:
        out = Path(tempfile.mkdtemp(prefix="aixlarity-check-"))
    else:
        out = out.resolve()
        out.mkdir(exist_ok=False, parents=True)
    print(f"本次紀錄 {out}", flush=True)
    sources = registered_sources(names)
    results = {n: {"state": "pending"} for n in names}
    receipt = dict(started=datetime.now(timezone.utc).isoformat(), state="incomplete", sources=sources, flows=results)

    def save():
        tmp = out / "receipt.tmp"
        tmp.write_text(json.dumps(receipt, indent=2, ensure_ascii=False)+"\n", encoding="utf-8")
        tmp.replace(out / "receipt.json")

    save()
    binary = None
    env = {**os.environ, "PYTHONOPTIMIZE": "", "PYTHONDONTWRITEBYTECODE": "1"}
    if any("binary" in FLOWS[n].needs for n in names):
        # Ask Cargo for the artifact it just checked. Do not guess which
        # target directory, profile, architecture, or helper a developer uses.
        build = ["cargo", "build", "--offline", "--locked", "-p", "aixlarity", "--message-format=json"]
        if release:
            build.append("--release")
        print(shlex.join(build), flush=True)
        built = subprocess.run(build, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True, env=env)
        binary, = [Path(r["executable"]) for line in built.stdout.splitlines() if (r := json.loads(line))
                   and r.get("executable") and r["target"]["name"] == "aixlarity"]
        receipt["binary"] = dict(profile="release" if release else "debug", sha256=stamp(binary))
        env["AIXLARITY_TEST_BINARY"] = str(binary)
        save()

    for name in names:
        dest = out / name
        dest.mkdir()
        args = command(name, str(dest), str(binary))
        cwd = ROOT / "cloud" if name == "phone" else ROOT
        if args[0] == "python3":
            args[0] = sys.executable
        record = results[name] = dict(state="incomplete", command=command(name))
        save()
        print(f"{name} · {FLOWS[name].title}", flush=True)
        try:
            done = subprocess.run(args, cwd=cwd, env=env, stdout=subprocess.PIPE, text=True)
            print(done.stdout, end="", flush=True)
            record["exit"] = done.returncode
            if done.returncode:
                record["state"] = "failed"
            elif observe(name, dest, done.stdout):
                save_summary(name, dest, done.stdout)
                record["state"] = "passed"
            record["artifacts"] = artifacts(dest)
        except OSError as exc:
            print(f"{name} 無法執行 {exc}", file=sys.stderr)
        print(f"{name} {record['state']}", flush=True)
        save()
    if changed := [p for p in sources if not (ROOT/p).is_file() or stamp(ROOT/p) != sources[p]]:
        receipt["changed"] = changed
    elif binary and (not binary.is_file() or stamp(binary) != receipt["binary"]["sha256"]):
        receipt["changed"] = ["binary"]
    elif all(r["state"] == "passed" for r in results.values()):
        receipt["state"] = "passed"
    elif any(r["state"] == "failed" for r in results.values()):
        receipt["state"] = "failed"
    receipt["finished"] = datetime.now(timezone.utc).isoformat()
    save()
    if receipt["state"] == "passed":
        try:
            audit(out)
        except (ValueError, OSError) as exc:
            receipt["state"] = "incomplete"
            save()
            raise ValueError(f"重新核對時發現問題，{exc}") from exc
    if "changed" in receipt:
        print("測試期間檔案有變動，請重跑受影響的項目。", *receipt["changed"], file=sys.stderr)
    return 0 if receipt["state"] == "passed" else 1


def main():
    p = argparse.ArgumentParser(description="從使用者操作選擇本機測試。預設只查詢。")
    p.add_argument("names", nargs="*", metavar="FLOW")
    p.add_argument("--path", action="append", default=[], help="從專案根目錄算起的檔案路徑")
    p.add_argument("--all", action="store_true", help="選取全部操作路徑")
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--run", action="store_true", help="實際執行選取的測試")
    mode.add_argument("--audit", type=Path, metavar="DIR", help="重新核對已完成的本機測試資料夾，不執行指令")
    mode.add_argument("--check", action="store_true", help="檢查登錄的原始碼與測試是否存在")
    mode.add_argument("--json", action="store_true", help="以 JSON 輸出測試計畫")
    p.add_argument("--release", action="store_true", help="以發行組態建置本機測試程式")
    p.add_argument("--out", type=Path, help="本次測試用的新資料夾")
    args = p.parse_args()
    selected = args.names or args.path
    if (args.all and selected) or (args.run and not (selected or args.all)):
        p.error("請指定操作路徑或 --all，兩者擇一。")
    if not args.run and (args.out or args.release):
        p.error("--release 與 --out 只適用於 --run。")
    if issues := inspect():
        p.error("\n".join(issues))
    try:
        if args.audit:
            if selected or args.all:
                p.error("--audit 會核對該輪所有紀錄，請不要再指定操作路徑。")
            print(f"本機紀錄與目前登錄的原始碼相符，共 {audit(args.audit)} 條操作路徑。未重新執行測試。")
            return 0
        names = choose(args.names, args.path)
        if args.run:
            return execute(names, args.out, args.release)
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        p.error(str(exc))
    if args.json:
        print(json.dumps({n: {**asdict(FLOWS[n]), "command": command(n)} for n in names}, ensure_ascii=False, indent=2))
    elif args.check:
        print(f"已核對 {len(FLOWS)} 條操作路徑的原始碼與測試檔。尚未執行測試。")
    else:
        for name in names:
            f = FLOWS[name]
            print(f"{name:12} {f.title}")
            if selected or args.all:
                print(f"  {f.steps}\n  預期　{f.expected}\n  若有異常　{f.recovery}")
                print("  " + ("cd cloud && " if name == "phone" else "") + shlex.join(command(name)))
                print("  " + ", ".join(f.sources))
        print("只列出操作路徑。加上 --run 才會執行。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
