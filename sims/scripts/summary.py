"""Render the local preview's optional results page. Requires markdown-it-py.

Only documented conditions enter the filters. The two versions always use
the same IDs. Step counts are comparable only when both versions finished.
"""

import json
import os
from pathlib import Path
from urllib.parse import unquote, urlsplit

from markdown_it import MarkdownIt

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT.parent / "target/local-preview"


def table():
    people = json.loads((ROOT / "panel.json").read_text())["people"]
    results = {}
    for line in (ROOT / "results.jsonl").read_text().splitlines():
        r = json.loads(line)
        name = (r["product"], r["person"])
        if name in results or r["evidence"] != "scripted":
            raise ValueError("Expected a single scripted result per case and version")
        results[name] = r["steps"] if r["done"] else None
    if len(results) != 2 * len(people) or len({p["id"] for p in people}) != len(people):
        raise ValueError("Panel and results must match")
    return [
        {
            **{k: p[k] for k in ("goal", "access", "engine", "market")},
            "old": results["v025", p["id"]],
            "now": results["current", p["id"]],
        }
        for p in people
    ]


def render(source, base=ROOT):
    # Reports are local, with links to this checkout. Resolve relative URLs
    # without writing machine-specific directories into the generated file.
    md = MarkdownIt("commonmark", {"html": False}).enable("table")
    tokens = md.parse(source)
    for token in tokens:
        for link in token.children or []:
            if link.type != "link_open":
                continue
            href = link.attrGet("href")
            target = urlsplit(href)
            if target.scheme == "https":
                link.attrSet("rel", "noreferrer noopener")
                continue
            if target.scheme or target.netloc or target.query:
                raise ValueError("Unexpected report link")
            file = (base / unquote(target.path)).resolve()
            if not file.is_relative_to(ROOT.parent) or not file.is_file():
                raise ValueError("Missing or non-project link")
            if file == ROOT / "preview.html":
                file = OUT / "畫面比較.html"
            link.attrSet(
                "href",
                os.path.relpath(file, OUT)
                + ("#" + target.fragment if target.fragment else ""),
            )
    return (
        md.renderer.render(tokens, md.options, {})
        .replace(
            "<table>",
            '<div class="scroll" tabindex="0" role="region" aria-label="可左右捲動的表格"><table>',
        )
        .replace("</table>", "</table></div>")
    )


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True, parents=True)
    report = (ROOT / "report-2026-12-30.md").read_text()
    intro, detail = report.split("## ", 1)
    instructions = (ROOT.parent / "experiments/mobile/README.md").read_text()
    guide = instructions.split("## 在同一台 Mac 試用", 1)[1].split("## 開發與重測", 1)[
        0
    ]
    output = (ROOT / "scripts/summary.html").read_text()
    for key, part in [
        (
            "DATA",
            json.dumps(table(), ensure_ascii=False, separators=(",", ":")).replace(
                "<", "\\u003c"
            ),
        ),
        ("INTRO", render(intro.split("\n", 1)[1])),
        ("REPORT", render("## " + detail)),
        ("GUIDE", render(guide)),
    ]:
        output = output.replace("<!--" + key + "-->", part)
    (OUT / "測試結果.html").write_text(output)
