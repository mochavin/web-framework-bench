#!/bin/bash
# Unified benchmark runner for PHP (Laravel), Go, JS, and Rust stacks.
#
# Usage:
#   bash run-bench.sh                       # all stacks
#   bash run-bench.sh rust                  # entire rust stack
#   bash run-bench.sh axum laravel-rust     # specific frameworks
#   bash run-bench.sh --smoke rust          # build + smoke test only (no load test)
set -e
cd "$(dirname "$0")"

PHP_LIST=(fpm swoole franken)
GO_LIST=(stdlib chi gin echo fiber laravel-go)
JS_LIST=(node node-cluster deno deno-parallel bun bun-reuseport)
RUST_LIST=(axum actix rocket loco laravel-rust)
ALL_LIST=("${PHP_LIST[@]}" "${GO_LIST[@]}" "${JS_LIST[@]}" "${RUST_LIST[@]}")

declare -A PORT_MAP=(
    [fpm]=8011 [swoole]=8012 [franken]=8013
    [stdlib]=8021 [chi]=8022 [gin]=8023 [echo]=8024 [fiber]=8025 [laravel-go]=8026
    [node]=8031 [node-cluster]=8032 [deno]=8033 [deno-parallel]=8034 [bun]=8035 [bun-reuseport]=8036
    [axum]=8041 [actix]=8042 [rocket]=8043 [loco]=8044 [laravel-rust]=8045
)

declare -A URL_MAP=(
    [fpm]="http://nginx-fpm" [swoole]="http://app-swoole:8000" [franken]="http://app-franken:8000"
    [stdlib]="http://app-stdlib:8000" [chi]="http://app-chi:8000" [gin]="http://app-gin:8000" [echo]="http://app-echo:8000" [fiber]="http://app-fiber:8000" [laravel-go]="http://app-laravel-go:8000"
    [node]="http://app-node:8000" [node-cluster]="http://app-node-cluster:8000" [deno]="http://app-deno:8000" [deno-parallel]="http://app-deno-parallel:8000" [bun]="http://app-bun:8000" [bun-reuseport]="http://app-bun-reuseport:8000"
    [axum]="http://app-axum:8000" [actix]="http://app-actix:8000" [rocket]="http://app-rocket:8000" [loco]="http://app-loco:8000" [laravel-rust]="http://app-laravel-rust:8000"
)

declare -A SVC_MAP=(
    [fpm]="app-fpm nginx-fpm" [swoole]="app-swoole" [franken]="app-franken"
    [stdlib]="app-stdlib" [chi]="app-chi" [gin]="app-gin" [echo]="app-echo" [fiber]="app-fiber" [laravel-go]="app-laravel-go"
    [node]="app-node" [node-cluster]="app-node-cluster" [deno]="app-deno" [deno-parallel]="app-deno-parallel" [bun]="app-bun" [bun-reuseport]="app-bun-reuseport"
    [axum]="app-axum" [actix]="app-actix" [rocket]="app-rocket" [loco]="app-loco" [laravel-rust]="app-laravel-rust"
)

declare -A PROFILE_MAP=(
    [fpm]=php [swoole]=php [franken]=php
    [stdlib]=go [chi]=go [gin]=go [echo]=go [fiber]=go [laravel-go]=go
    [node]=js [node-cluster]=js [deno]=js [deno-parallel]=js [bun]=js [bun-reuseport]=js
    [axum]=rust [actix]=rust [rocket]=rust [loco]=rust [laravel-rust]=rust
)

GREEN='\033[0;32m'; RED='\033[0;31m'; YELLOW='\033[1;33m'; BLUE='\033[0;34m'; CYAN='\033[0;36m'; NC='\033[0m'

SMOKE_ONLY=0
TARGETS=()
for arg in "$@"; do
    case "$arg" in
        --smoke) SMOKE_ONLY=1 ;;
        all)  TARGETS+=("${ALL_LIST[@]}") ;;
        php)  TARGETS+=("${PHP_LIST[@]}") ;;
        go)   TARGETS+=("${GO_LIST[@]}") ;;
        js)   TARGETS+=("${JS_LIST[@]}") ;;
        rust) TARGETS+=("${RUST_LIST[@]}") ;;
        *)    TARGETS+=("$arg") ;;
    esac
done
if [ ${#TARGETS[@]} -eq 0 ]; then
    TARGETS=("${ALL_LIST[@]}")
fi

# Validate targets & collect needed compose profiles and services
PROFILES=()
SERVICES=(db)
for rt in "${TARGETS[@]}"; do
    if [ -z "${PORT_MAP[$rt]:-}" ]; then
        echo -e "${RED}Unknown target: ${rt}${NC}"
        echo "Valid stacks: all, php, go, js, rust"
        echo "Valid runtimes: ${ALL_LIST[*]}"
        exit 1
    fi
    prof="${PROFILE_MAP[$rt]}"
    if [[ ! " ${PROFILES[*]} " =~ " ${prof} " ]]; then
        PROFILES+=("$prof")
    fi
    for s in ${SVC_MAP[$rt]}; do
        SERVICES+=("$s")
    done
done

# Ensure .env exists with APP_KEY when PHP stack is included
if [[ " ${PROFILES[*]} " =~ " php " ]] && [ ! -f .env ]; then
    echo "APP_KEY=base64:$(openssl rand -base64 32)" > .env
    echo -e "${YELLOW}Generated .env with random APP_KEY for Laravel.${NC}"
fi

PROFILE_ARGS=()
for p in "${PROFILES[@]}"; do
    PROFILE_ARGS+=(--profile "$p")
done

TIMESTAMP=$(date +%Y%m%d_%H%M%S)
RESULTS_DIR="./results/${TIMESTAMP}"
mkdir -p "$RESULTS_DIR"
chmod a+rwX ./results "$RESULTS_DIR"  # k6 container runs as non-root

echo -e "${BLUE}[1/4] Building images for: ${TARGETS[*]}...${NC}"
docker compose "${PROFILE_ARGS[@]}" build "${SERVICES[@]:1}"

echo -e "${BLUE}[2/4] Starting services...${NC}"
docker compose "${PROFILE_ARGS[@]}" up -d "${SERVICES[@]}"

echo -e "${BLUE}[3/4] Waiting for services + smoke tests...${NC}"
for rt in "${TARGETS[@]}"; do
    port="${PORT_MAP[$rt]}"
    url="${URL_MAP[$rt]}"
    for _ in $(seq 90); do
        curl -sf "http://localhost:${port}/api/health" >/dev/null && break
        sleep 1
    done
    if docker compose "${PROFILE_ARGS[@]}" --profile bench run --rm \
        -e BASE_URL="${url}" -e K6_OUT= \
        k6 run --quiet /scripts/smoke.js >/dev/null 2>&1; then
        echo -e "  ${GREEN}✓ ${rt} (port ${port})${NC}"
    else
        echo -e "  ${RED}✗ ${rt} smoke test failed${NC}"; exit 1
    fi
done

if [ "$SMOKE_ONLY" -eq 1 ]; then
    echo -e "${GREEN}All smoke tests passed.${NC}"
    exit 0
fi

echo -e "${BLUE}[4/4] Running benchmarks...${NC}"
for i in "${!TARGETS[@]}"; do
    rt="${TARGETS[$i]}"
    url="${URL_MAP[$rt]}"
    # Reset posts to the 100 seeded rows before every runtime for fairness.
    docker compose exec -T db psql -q -U bench -d web_bench \
        -c "DELETE FROM posts WHERE id > 100" -c "VACUUM ANALYZE posts" >/dev/null
    echo -e "${CYAN}━━━ Benchmarking: ${rt^^} (${url}) ━━━${NC}"
    docker compose "${PROFILE_ARGS[@]}" --profile bench run --rm \
        -e BASE_URL="${url}" \
        -e RUNTIME="${rt}" \
        -e K6_OUT="${K6_RAW:+json=/results/${TIMESTAMP}/${rt}_raw.json}" \
        k6 run /scripts/benchmark.js 2>&1 | tee "${RESULTS_DIR}/${rt}_output.txt"
    if [ "$i" -lt $((${#TARGETS[@]} - 1)) ]; then
        echo -e "${YELLOW}  Cooling down for 10 seconds...${NC}"; sleep 10
    fi
done

echo -e "${YELLOW}[Report] Generating benchmark-report.html...${NC}"
python3 report/build.py --in results --out benchmark-report.html
echo -e "${GREEN}Done.${NC} Results in ${RESULTS_DIR}/, report in benchmark-report.html"
