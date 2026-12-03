#!/usr/bin/env python3
"""Builds the unified multi-stack benchmark HTML report from k6 JSON summaries.

Zero external dependencies (Python 3 stdlib only).

Usage:
  python3 report/build.py [--in benchmarks/2026-11-07_azure-d4as-v6] [--date 2026-11-07] [--out docs/index.html]
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import sys
from pathlib import Path

RUNTIMES = {
    "php": [
        {"key": "fpm", "label": "PHP-FPM", "detail": "Laravel 12 · Nginx + PHP-FPM 8.3", "hue": "php", "multi": True},
        {"key": "swoole", "label": "Swoole", "detail": "Laravel 12 · Octane + Swoole", "hue": "php", "multi": True},
        {"key": "franken", "label": "FrankenPHP", "detail": "Laravel 12 · Octane + FrankenPHP", "hue": "php", "multi": True},
    ],
    "go": [
        {"key": "stdlib", "label": "Go net/http", "detail": "Go 1.26 · standard library", "hue": "go", "multi": True},
        {"key": "chi", "label": "Go Chi", "detail": "Go 1.26 · go-chi/chi v5", "hue": "go", "multi": True},
        {"key": "gin", "label": "Go Gin", "detail": "Go 1.26 · gin-gonic/gin", "hue": "go", "multi": True},
        {"key": "echo", "label": "Go Echo", "detail": "Go 1.26 · labstack/echo v4", "hue": "go", "multi": True},
        {"key": "fiber", "label": "Go Fiber", "detail": "Go 1.26 · gofiber/fiber v2 (fasthttp)", "hue": "go", "multi": True},
        {"key": "laravel-go", "label": "Laravel Go", "detail": "Go 1.27 · go.laravel.com v0.1.1", "hue": "laravel", "multi": True},
    ],
    "js": [
        {"key": "node", "label": "Node.js", "detail": "node:http · 1 process", "hue": "node", "multi": False},
        {"key": "node-cluster", "label": "Node.js cluster", "detail": "node:cluster · 1 worker/CPU", "hue": "node", "multi": True},
        {"key": "deno", "label": "Deno", "detail": "deno serve · 1 isolate", "hue": "deno", "multi": False},
        {"key": "deno-parallel", "label": "Deno --parallel", "detail": "deno serve --parallel · 1/CPU", "hue": "deno", "multi": True},
        {"key": "bun", "label": "Bun", "detail": "Bun.serve · 1 process", "hue": "bun", "multi": False},
        {"key": "bun-reuseport", "label": "Bun reusePort", "detail": "Bun.serve · 1/CPU SO_REUSEPORT", "hue": "bun", "multi": True},
    ],
    "rust": [
        {"key": "axum", "label": "Rust Axum", "detail": "Axum 0.8 · Tokio + SQLx", "hue": "rust", "multi": True},
        {"key": "actix", "label": "Rust Actix-web", "detail": "Actix-web 4 · Tokio + SQLx", "hue": "rust", "multi": True},
        {"key": "rocket", "label": "Rust Rocket", "detail": "Rocket 0.5 · Tokio + SQLx", "hue": "rust", "multi": True},
        {"key": "loco", "label": "Rust Loco", "detail": "Loco 1.3 · Axum + SQLx", "hue": "rust", "multi": True},
        {"key": "laravel-rust", "label": "Laravel Rust", "detail": "laravel-rust · Tokio + SQLx", "hue": "laravel", "multi": True},
    ],
}

SCENARIOS = [
    {"key": "health_check", "label": "Health check", "vus": "5000", "trend": "health_duration"},
    {"key": "read_posts", "label": "List 20 posts", "vus": "1000 ramp", "trend": "list_posts_duration"},
    {"key": "single_post", "label": "Single post", "vus": "3000", "trend": "single_post_duration"},
    {"key": "write_posts", "label": "Create post", "vus": "2000", "trend": "create_post_duration"},
    {"key": "heavy_compute", "label": "Heavy compute", "vus": "2000", "trend": "heavy_duration"},
]


def find_summary(root: Path, stack: str, key: str) -> Path | None:
    candidates = [root / stack, root]
    pattern = re.compile(rf"^{re.escape(key)}_\d{{4}}-.*\.json$")
    for directory in candidates:
        if not directory.is_dir():
            continue
        exact = directory / f"{key}.json"
        if exact.is_file():
            return exact
        matches = sorted(p for p in directory.iterdir() if p.is_file() and pattern.match(p.name))
        if matches:
            return matches[-1]
    return None


def metric_val(metrics: dict, name: str, stat: str) -> float:
    return float(metrics.get(name, {}).get("values", {}).get(stat, 0.0))


def load_stack(root: Path, stack: str) -> list[dict]:
    rows = []
    for rt in RUNTIMES[stack]:
        path = find_summary(root, stack, rt["key"])
        if not path:
            continue
        payload = json.loads(path.read_text(encoding="utf-8"))
        metrics = payload.get("metrics", {})
        ok_key = (
            "http_req_duration{expected_response:true}"
            if "http_req_duration{expected_response:true}" in metrics
            else "http_req_duration"
        )
        rows.append(
            {
                **rt,
                "stack": stack,
                "source": path.name,
                "reqs": metric_val(metrics, "http_reqs", "count"),
                "rps": metric_val(metrics, "http_reqs", "rate"),
                "failed": metric_val(metrics, "http_req_failed", "rate") * 100.0,
                "avg": metric_val(metrics, ok_key, "avg"),
                "p95": metric_val(metrics, ok_key, "p(95)"),
                "scenAvg": [metric_val(metrics, s["trend"], "avg") for s in SCENARIOS],
                "scenP95": [metric_val(metrics, s["trend"], "p(95)") for s in SCENARIOS],
            }
        )
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description="Build unified web-framework-bench HTML report.")
    parser.add_argument("--in", dest="input_dir", default="results", help="Directory containing k6 JSON summaries")
    parser.add_argument("--out", default="benchmark-report.html", help="Output HTML file path")
    parser.add_argument(
        "--date",
        default=datetime.date.today().isoformat(),
        help="Run date label (YYYY-MM-DD)",
    )
    args = parser.parse_args()

    root = Path(args.input_dir)
    stacks = {stack: load_stack(root, stack) for stack in ("rust", "go", "js", "php")}
    loaded = [r["key"] for rows in stacks.values() for r in rows]
    if not loaded:
        print(f"error: no k6 summaries found in {root}", file=sys.stderr)
        return 1

    data = {
        "stacks": stacks,
        "date": args.date,
        "scenarios": [{"key": s["key"], "label": s["label"], "vus": s["vus"]} for s in SCENARIOS],
    }
    encoded = json.dumps(data).replace("<", "\\u003c")

    template_path = Path(__file__).resolve().parent / "page.html"
    template = template_path.read_text(encoding="utf-8")
    html = template.replace("/*DATA*/null", encoded, 1)

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(html, encoding="utf-8")
    print(f"wrote {out_path} ({len(loaded)} runtimes: {', '.join(loaded)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
