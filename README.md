# Web Framework Benchmark: PHP (Laravel) vs Go vs JS vs Rust

Unified HTTP & database benchmark comparing **20 runtimes/frameworks across 4 stacks** — all implementing the exact same 5-endpoint REST API, PostgreSQL 16 schema, validation rules, CPU workload, and [k6](https://k6.io/) load scenarios in Docker Compose.

**Live results page:** https://bench.avin.my.id (GitHub Pages)

## Latest Laravel Go Result (2026-12-03, Azure `Standard_D4as_v6` 4 vCPU)

| Runtime | Total Requests | Throughput | Failed | Avg Latency | p95 Latency | Heavy Compute (avg) |
|---|---:|---:|---:|---:|---:|---:|
| **Laravel Go** | 1,104,763 | 5,433 req/s | 0.00% | 163.9 ms | 337.3 ms | 2,928 ms |

## Latest Rust Results (2026-12-02, Azure `Standard_D4as_v6` 4 vCPU)

| Runtime | Total Requests | Throughput | Failed | Avg Latency | p95 Latency | Heavy Compute (avg) |
|---|---:|---:|---:|---:|---:|---:|
| **Rust Actix-web** | **1,291,184** | **6,411 req/s** | 0.00% | 125.0 ms | 295.4 ms | **1,324 ms** |
| **Rust Axum** | 1,271,903 | 6,305 req/s | 0.00% | **120.2 ms** | **274.0 ms** | 1,540 ms |
| **Rust Loco** | 1,269,315 | 6,292 req/s | 0.00% | 123.2 ms | 311.6 ms | 1,512 ms |
| **Rust Rocket** | 1,247,648 | 6,177 req/s | 0.00% | 125.3 ms | 298.9 ms | 1,483 ms |
| **Laravel Rust** | 1,147,293 | 5,696 req/s | 0.00% | 156.0 ms | 400.9 ms | 1,504 ms |

*For reference on the same VM: Bun 6,288 req/s (8,652 ms heavy), Go Fiber 6,170 req/s (2,830 ms heavy), Laravel PHP FrankenPHP 771 req/s (30,065 ms heavy).*

Unifies:
- `fpm-vs-swoole-vs-franken` — Laravel 12 on PHP-FPM, Swoole, FrankenPHP
- `go-framework-bench` — Go `net/http`, Chi, Gin, Echo, Fiber, and **Laravel Go (`laravel-go`)**
- `js-runtime-bench` — Node.js, Deno, Bun (single-process & worker-per-CPU)
- **NEW `stacks/rust/`** — Axum, Actix-web, Rocket, Loco, and **Laravel Rust (`laravel-rust`)**

## Stacks & Ports

| Stack | Profile | Runtime / Framework | Host Port | Notes |
|---|---|---|---|---|
| **PHP** | `php` | `fpm` | 8011 | Laravel 12 · Nginx → PHP-FPM 8.3 (100 static children) |
| **PHP** | `php` | `swoole` | 8012 | Laravel 12 · Octane + Swoole (`--workers=auto`) |
| **PHP** | `php` | `franken` | 8013 | Laravel 12 · Octane + FrankenPHP (`--workers=auto`) |
| **Go** | `go` | `stdlib` | 8021 | Go 1.26 `net/http` (`ServeMux`) |
| **Go** | `go` | `chi` | 8022 | `go-chi/chi/v5` |
| **Go** | `go` | `gin` | 8023 | `gin-gonic/gin` (release mode, no logger) |
| **Go** | `go` | `echo` | 8024 | `labstack/echo/v4` (no logger) |
| **Go** | `go` | `fiber` | 8025 | `gofiber/fiber/v2` (fasthttp) |
| **Go** | `go` | `laravel-go` | 8026 | Official Laravel for Go (`go.laravel.com` v0.1.1, Go 1.27) |
| **JS** | `js` | `node` / `node-cluster` | 8031 / 8032 | Node.js `node:http` (1 process / 1 worker per CPU) |
| **JS** | `js` | `deno` / `deno-parallel` | 8033 / 8034 | Deno `deno serve` (1 isolate / `--parallel`) |
| **JS** | `js` | `bun` / `bun-reuseport` | 8035 / 8036 | Bun `Bun.serve` (1 process / `reusePort`) |
| **Rust** | `rust` | `axum` | 8041 | Axum 0.8 + Tokio + SQLx |
| **Rust** | `rust` | `actix` | 8042 | Actix-web 4 + SQLx |
| **Rust** | `rust` | `rocket` | 8043 | Rocket 0.5 + SQLx |
| **Rust** | `rust` | `loco` | 8044 | Loco 1.3 (Axum-based) + SQLx |
| **Rust** | `rust` | `laravel-rust` | 8045 | Official Laravel for Rust (`laravel-rust`) + SQLx |

## Quick Start

```bash
# Smoke-test a single stack (builds images, starts Postgres + apps, runs k6 smoke test)
bash run-bench.sh --smoke rust
bash run-bench.sh --smoke go
bash run-bench.sh --smoke js
bash run-bench.sh --smoke php

# Run the full k6 benchmark for a stack or specific frameworks
bash run-bench.sh rust
bash run-bench.sh axum actix laravel-rust
bash run-bench.sh all
```

## Rebuild the Static Report

Zero external dependencies (Python 3 stdlib only):

```bash
# From live results/
python3 report/build.py --in results --out benchmark-report.html

# From committed 2026-11-07 summaries -> GitHub Pages static site
python3 report/build.py --in benchmarks/2026-11-07_azure-d4as-v6 --date 2026-11-07 --out docs/index.html
```

## Endpoints

| Endpoint | Method | Description |
|---|---|---|
| `/api/health` | GET | `{"status":"ok","runtime":...,"timestamp":...}` (no DB) |
| `/api/posts` | GET | 20 latest posts (`ORDER BY created_at DESC LIMIT 20`) |
| `/api/posts/{id}` | GET | Single post, 404 if missing |
| `/api/posts` | POST | Create post (`title` required max 255, `body` required; 422 on error) |
| `/api/heavy` | GET | Recursive `fibonacci(30)` + 100 MD5 hashes + JSON round-trip |

## GitHub Pages + Cloudflare Access (`bench.avin.my.id`)

1. Enable GitHub Pages in repo settings: **Settings → Pages → Source: GitHub Actions** (uses `.github/workflows/pages.yml`, deploying `docs/` with `docs/CNAME` = `bench.avin.my.id`).
2. In **Cloudflare DNS** for `avin.my.id`, add a `CNAME` record:
   - **Name:** `bench`
   - **Target:** `mochavin.github.io`
   - **Proxy status:** Proxied (orange cloud) — required for Cloudflare Access!
3. In **Cloudflare Zero Trust → Access → Applications**, add a Self-Hosted application for `bench.avin.my.id` with your desired Access policy.

## Project Structure

```
├── stacks/
│   ├── php/          # Laravel 12 (FPM, Swoole, FrankenPHP)
│   ├── go/           # Go (stdlib, chi, gin, echo, fiber, laravel-go)
│   ├── js/           # JS (node, deno, bun + multi-worker)
│   └── rust/         # Rust workspace (common + axum, actix, rocket, loco, laravel-rust)
├── k6/               # Shared k6 benchmark.js & smoke.js
├── report/           # build.py + page.html template
├── docs/             # Static GitHub Pages site (index.html + CNAME)
├── benchmarks/       # Committed raw k6 JSON summaries
├── docker-compose.yml
└── run-bench.sh
```
