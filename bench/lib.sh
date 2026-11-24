# shellcheck shell=bash disable=SC2034
# Shared by row.sh and reference.sh (sourced, not run). Only containers named fa-bench-* are
# ever started, stopped or removed here, and only one at a time.

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
IMAGE=feralos-assistant-bench:edge
LIMIT=1500m
CACHE_RAM_MIB=128 # prompt cache cap of the memory run: 128 MiB holds about two cached prompts
MEMORY_CASES=60
# The fixed server settings of the plan ("Fixed inputs"); the container adds --cpuset-cpus 0-3.
# The model flags are data/model-servers/chat.args, one argument per line: the file the product
# (`assistant serve`, crates/assistant/src/supervise.rs) starts its own server with.
mapfile -t CHAT_ARGS < "$ROOT/data/model-servers/chat.args"
SERVER_ARGS=(-t 4 "${CHAT_ARGS[@]}" --host 0.0.0.0 --port 8080)
SETTINGS="llama-server ${SERVER_ARGS[*]}; cpuset 0-3; image $IMAGE"
SERVER_EXTRA=() # per-start llama-server flags after the fixed ones (row.sh: the capped prompt cache)
NAME=""

die() { echo "error: $*" >&2; exit 1; }

# Container removal runs at every exit, for the one container this script started.
cleanup() { [ -n "$NAME" ] && docker rm -f "$NAME" >/dev/null 2>&1; NAME=""; }
trap cleanup EXIT
trap 'exit 130' INT TERM

# Host check of the plan: AVX2 and no AVX512, unless --allow-other-cpu.
check_host() {
  local flags
  flags=$(grep -m1 '^flags' /proc/cpuinfo)
  [ "$1" = yes ] && return 0
  case " $flags " in *" avx2 "*) ;; *) die "host has no AVX2 (use --allow-other-cpu)" ;; esac
  case "$flags" in *avx512*) die "host has AVX512 (use --allow-other-cpu)" ;; esac
}

check_tools() {
  local t
  for t in docker jq curl sha256sum awk; do command -v "$t" >/dev/null || die "$t not found"; done
}

ensure_image() {
  docker image inspect "$IMAGE" >/dev/null 2>&1 ||
    docker build -q -t "$IMAGE" -f "$ROOT/bench/Containerfile" "$ROOT/bench" >/dev/null ||
    die "cannot build $IMAGE"
}

build_evalrun() {
  (cd "$ROOT" && cargo build --release -q -p evalrun) || die "cargo build failed"
  EVALRUN="$ROOT/target/release/evalrun"
}

# model_field <name> <key>: a value of bench/models.toml.
model_field() {
  awk -v want="$1" -v key="$2" '
    /^\[\[model\]\]/ { hit = 0; next }
    $1 == "name" { gsub(/^[^"]*"|"[^"]*$/, ""); hit = ($0 == want); next }
    hit && $1 == key { gsub(/^[^"]*"|"[^"]*$/, ""); print; exit }
  ' "$ROOT/bench/models.toml"
}

# verify_model <name>: sets MODEL_FILE; refuses a file whose hash differs from models.toml.
verify_model() {
  local file want got
  file=$(model_field "$1" file)
  want=$(model_field "$1" sha256)
  [ -n "$file" ] && [ -n "$want" ] || die "$1 is not in bench/models.toml"
  [ -f "$ROOT/models/$file" ] || die "models/$file is missing"
  got=$(sha256sum "$ROOT/models/$file" | cut -d' ' -f1)
  [ "$got" = "$want" ] || die "models/$file has SHA-256 $got, models.toml says $want"
  MODEL_FILE=$file
  MODEL_SHA=$want
}

# start_server <tag> <file> [extra docker run flags]: sets NAME, CONTAINER_ID, PORT; returns when
# GET /health answers 200. A server that dies while loading (the memory limit) fails the call.
start_server() {
  local tag=$1 file=$2
  shift 2
  NAME="fa-bench-$$-$tag"
  CONTAINER_ID=$(docker run -d --name "$NAME" --cpuset-cpus 0-3 -p 127.0.0.1::8080 \
    -v "$ROOT/models:/models:ro" "$@" "$IMAGE" llama-server -m "/models/$file" "${SERVER_ARGS[@]}" "${SERVER_EXTRA[@]}") ||
    die "docker run failed"
  PORT=$(docker port "$NAME" 8080/tcp | head -1 | sed 's/.*://')
  until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/health")" = 200 ]; do
    [ "$(docker inspect -f '{{.State.Running}}' "$NAME")" = true ] || return 1
    sleep 0.2 # poll interval of the readiness check, not a guess at readiness
  done
}

is_running() { [ "$(docker inspect -f '{{.State.Running}}' "$NAME" 2>/dev/null)" = true ]; }
