#!/usr/bin/env bash
# Trains the small model of the assistant: generates the training set, builds the training image
# and runs it. Design note: docs/designs/training.md.
#
# usage: training/run.sh        the real run, on the RTX 3060 only
#        training/run.sh dry    two updates on the processor, no graphics card: proves the pipeline
#
# WORK (default ~/Backups/claude-jobs/feralos-assistant/training) receives the set, the base
# weights (hf/, 3.1 GB, downloaded once) and the result (out/); none of it belongs in the repository.
# LLAMA (default ~/.local/state/x570-engines/llama.cpp) is the local llama.cpp checkout the
# converter and the quantizer are taken from, at the commit pinned below.
# SHARE (default 100) is the percentage of the examples of each frame that is trained on: a
# smaller share shortens the run (docs/designs/training.md, "Round four").
# CPUS (default 12) is the number of build jobs and, for the dry run, of processor cores.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${WORK:-$HOME/Backups/claude-jobs/feralos-assistant/training}
LLAMA=${LLAMA:-$HOME/.local/state/x570-engines/llama.cpp}
COMMIT=de32b268c4ad55d45f3b7b16c029f4e077f4ba74
IMAGE=feralos-assistant-train:1
CARD="RTX 3060"
NEED_MIB=10000
mode=${1:-real}
die() { echo "error: $*" >&2; exit 1; }
case "$mode" in real | dry) ;; *) die "usage: training/run.sh [dry]" ;; esac

mkdir -p "$WORK/set" "$WORK/hf"
(cd "$ROOT" && cargo build --release -q -j "${CPUS:-12}" -p evalrun) || die "cargo build failed"
"$ROOT/target/release/evalrun" trainset --out "$WORK/set" --seed 1 --share "${SHARE:-100}" | tee "$WORK/set/counts.txt" | tail -n 2

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
  context=$(mktemp -d "$WORK/context.XXXXXX")
  trap 'rm -rf "$context"' EXIT
  mkdir "$context/llama.cpp"
  git -C "$LLAMA" archive "$COMMIT" | tar -x -C "$context/llama.cpp" || die "no commit $COMMIT in $LLAMA"
  docker build -t "$IMAGE" -f "$ROOT/training/Containerfile" "$context" || die "cannot build $IMAGE"
fi

# train.py is mounted, not copied into the image, so an edit needs no rebuild; the container has
# no account for the caller's number, and torch asks for a user name, so one is given
common=(--rm -e BASE -e REVISION -e NAME -e OUT --user "$(id -u):$(id -g)" -e HOME=/work -e USER=trainer
  -v "$WORK:/work" -v "$ROOT/training/train.py:/opt/train.py:ro")

# The one step that contacts the network: the base weights of the pinned revision, downloaded
# once into $WORK/hf. The mark is written only after a download that ended well, so one that was
# interrupted is made again.
revision=${REVISION:-$(sed -n 's/^REVISION = os.environ.get("REVISION", "\(.*\)")$/\1/p' "$ROOT/training/train.py")}
[ -n "$revision" ] || die "no REVISION in the environment or in training/train.py"
mark="$WORK/hf/fetched-$revision"
if [ ! -e "$mark" ]; then
  docker run "${common[@]}" --name fa-train-fetch -e FETCH=1 "$IMAGE" || die "cannot download the base weights"
  touch "$mark"
fi

# Every step after it (training, merge, conversion, quantization) runs without a network and with
# the offline switches of the libraries: a missing file is an error at once, never a download.
args=("${common[@]}" --name "fa-train-$mode" --network none
  -e HF_HUB_OFFLINE=1 -e TRANSFORMERS_OFFLINE=1)
if [ "$mode" = dry ]; then
  args+=(-e DRY=1 --cpus "${CPUS:-12}")
else
  # the compute card by name, never by position, and only when the model fleet has left it free
  row=$(nvidia-smi --query-gpu=uuid,name,memory.free --format=csv,noheader,nounits | grep "$CARD") ||
    die "no $CARD found"
  [ "$(wc -l <<<"$row")" = 1 ] || die "more than one $CARD"
  uuid=${row%%,*} free=${row##*, }
  [ "$free" -ge "$NEED_MIB" ] ||
    die "the $CARD has $free MiB free, $NEED_MIB needed: a model of the fleet is loaded (gpu-unload frees it)"
  args+=(--gpus "device=$uuid")
fi
docker run "${args[@]}" "$IMAGE" 2>&1 | tee "$WORK/train-$mode.log"
