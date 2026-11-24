#!/usr/bin/env bash
# Both forms of the window against a compositor of their own (sway, headless, software drawing):
# nothing appears on the desktop, no graphics card is used. Needs sway, swaymsg, jq, and the debug
# builds of `assistant` (this workspace) and `assistant-window` (this crate).
#
# Checks: the floating form asks the compositor for a layer-shell surface on the overlay layer,
# anchored to the top, 720 by 480, keyboard focus on demand, and the compositor grants it; a
# second `--toggle` closes it and the service sees it go while the conversation stays; the
# ordinary form opens a window with the application identifier org.feralos.Assistant.
# Every wait is for a condition (a line of the protocol trace, the service's own count); a wait
# ends with an error when the program it waits on is gone.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
for tool in sway swaymsg jq; do command -v "$tool" >/dev/null || { echo "error: $tool not found" >&2; exit 2; }; done
PATH=$ROOT/target/debug:$ROOT/crates/assistant-window/target/debug:$PATH
[ -x "$ROOT/target/debug/assistant" ] && [ -x "$ROOT/crates/assistant-window/target/debug/assistant-window" ] ||
  { echo "error: build first: cargo build -p assistant; (cd crates/assistant-window && cargo build)" >&2; exit 2; }

# a socket path is at most 107 bytes: the runtime folder must be short
RUN=$(mktemp -d "${TMPDIR:-/tmp}/fa-window.XXXXXX")
SWAY="" WINDOW=""
cleanup() {
  assistant stop --socket "$RUN/s.sock" >/dev/null 2>&1 || true
  [ -n "$WINDOW" ] && kill "$WINDOW" 2>/dev/null || true
  [ -n "$SWAY" ] && kill "$SWAY" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$RUN"
}
trap cleanup EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

export XDG_RUNTIME_DIR=$RUN XDG_STATE_HOME=$RUN/state
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK NIRI_SOCKET
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 ICED_BACKEND=tiny-skia
cd "$RUN"
echo 'output HEADLESS-1 resolution 1280x800' >sway.conf
sway -c sway.conf >sway.log 2>&1 &
SWAY=$!
until compgen -G "$RUN/wayland-*" >/dev/null && compgen -G "$RUN/sway-ipc.*.sock" >/dev/null; do
  kill -0 "$SWAY" 2>/dev/null || { cat sway.log >&2; fail "the compositor did not start"; }
done
WAYLAND_DISPLAY=$(basename "$(compgen -G "$RUN/wayland-*" | grep -v '\.lock$' | head -1)")
SWAYSOCK=$(compgen -G "$RUN/sway-ipc.*.sock" | head -1)
export WAYLAND_DISPLAY SWAYSOCK

assistant start --no-model-servers --idle-seconds 0 --socket "$RUN/s.sock" >/dev/null
front_ends() { assistant status --socket "$RUN/s.sock" | sed -n 's/.*front ends connected: \([0-9]*\), conversations: \([0-9]*\).*/\1 \2/p'; }
# until_front_ends <"clients conversations"> <process that must stay alive, or "">
until_front_ends() {
  until [ "$(front_ends)" = "$1" ]; do
    [ -z "$2" ] || kill -0 "$2" 2>/dev/null || fail "the window ended before the service counted $1"
  done
}

# 1. the floating form
WAYLAND_DEBUG=1 assistant-window --floating --toggle --socket "$RUN/s.sock" >floating.log 2>&1 &
WINDOW=$!
until grep -q 'zwlr_layer_surface_v1#[0-9]*\.ack_configure' floating.log; do
  kill -0 "$WINDOW" 2>/dev/null || { tail -n 5 floating.log >&2; fail "the floating window ended before its surface was granted"; }
done
for want in 'get_layer_surface(new id zwlr_layer_surface_v1#[0-9]*, wl_surface#[0-9]*, nil, 3, "feralos-assistant")' \
  'set_anchor(1)' 'set_keyboard_interactivity(2)' 'set_size(720, 480)' 'configure([0-9]*, 720, 480)'; do
  grep -q "$want" floating.log || fail "the floating window never sent or got: $want"
done
until_front_ends "1 1" "$WINDOW"
# 2. the second toggle closes it; the conversation stays in the service
assistant-window --floating --toggle --socket "$RUN/s.sock" || fail "the second toggle failed"
wait "$WINDOW" || fail "the floating window did not end cleanly"
WINDOW=""
until_front_ends "0 1" ""
# 3. the ordinary form
assistant-window --socket "$RUN/s.sock" >window.log 2>&1 &
WINDOW=$!
until swaymsg -t get_tree -r | jq -e '[.. | objects | select(.app_id? == "org.feralos.Assistant")] | length == 1' >/dev/null; do
  kill -0 "$WINDOW" 2>/dev/null || { tail -n 5 window.log >&2; fail "the ordinary window ended before it was shown"; }
done
until_front_ends "1 1" "$WINDOW"
echo "PASS: floating form (layer surface, toggle), ordinary form (application identifier)"
