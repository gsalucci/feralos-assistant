#!/usr/bin/env bash
# The windows against a compositor of their own (sway, headless, software drawing): nothing
# appears on the desktop, no graphics card is used. Needs sway, swaymsg, jq, and the debug builds
# of `assistant` (this workspace) and `assistant-window` (this crate).
#
# With the overlay on (the default):
#   1. `--button` asks for a 56 by 56 layer surface in the bottom right corner that never takes
#      the keyboard, and starts nothing else: no service runs (the assistant speaks when asked).
#   2. `--toggle` (the key) reaches the running button: the balloon's surface appears, with
#      keyboard focus on demand, and the conversation opens in the service.
#   3. `--toggle` again: the balloon's surface is destroyed, the button and the conversation stay.
#   4. A second `--button` ends at once.
# With `overlay = off` in the settings:
#   5. `--button` ends at once and shows nothing.
#   6. `--toggle` opens the ordinary window (application identifier org.feralos.Assistant);
#      `--toggle` again closes it.
# Every wait is for a condition (a line of the protocol trace, the service's own count, the
# compositor's window list); a wait ends with an error when the program it waits on is gone.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
for tool in sway swaymsg jq; do command -v "$tool" >/dev/null || { echo "error: $tool not found" >&2; exit 2; }; done
PATH=$ROOT/target/debug:$ROOT/crates/assistant-window/target/debug:$PATH
[ -x "$ROOT/target/debug/assistant" ] && [ -x "$ROOT/crates/assistant-window/target/debug/assistant-window" ] ||
  { echo "error: build first: cargo build -p assistant; (cd crates/assistant-window && cargo build)" >&2; exit 2; }

# a socket path is at most 107 bytes: the runtime folder must be short
RUN=$(mktemp -d "${TMPDIR:-/tmp}/fa-window.XXXXXX")
SWAY="" BUTTON="" WINDOW=""
cleanup() {
  assistant stop --socket "$RUN/feralos-assistant/service.sock" >/dev/null 2>&1 || true
  for pid in $BUTTON $WINDOW $SWAY; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  rm -rf "$RUN"
}
trap cleanup EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

export XDG_RUNTIME_DIR=$RUN XDG_STATE_HOME=$RUN/state XDG_CONFIG_HOME=$RUN/config XDG_CONFIG_DIRS=$RUN/xdg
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

SERVICE=$RUN/feralos-assistant/service.sock
front_ends() { assistant status --socket "$SERVICE" | sed -n 's/.*front ends connected: \([0-9]*\), conversations: \([0-9]*\).*/\1 \2/p'; }
# until_front_ends <"clients conversations"> <process that must stay alive>
until_front_ends() {
  until [ "$(front_ends)" = "$1" ]; do
    kill -0 "$2" 2>/dev/null || fail "the window ended before the service counted $1"
  done
}
# until_traced <pattern> <process>: a line of the button's protocol trace
until_traced() {
  until grep -q "$1" button.log; do
    kill -0 "$2" 2>/dev/null || { tail -n 5 button.log >&2; fail "the button ended before: $1"; }
  done
}
surface_of() { sed -n "s/.*get_layer_surface(new id zwlr_layer_surface_v1#\([0-9]*\),.*\"$1\").*/\1/p" button.log | tail -n 1; }

# 1. the button, alone
WAYLAND_DEBUG=1 assistant-window --button >button.log 2>&1 &
BUTTON=$!
until_traced 'get_layer_surface(new id zwlr_layer_surface_v1#[0-9]*, wl_surface#[0-9]*, nil, 2, "feralos-assistant-button")' "$BUTTON"
b=$(surface_of feralos-assistant-button)
until_traced "zwlr_layer_surface_v1#$b\.ack_configure" "$BUTTON"
for want in "#$b\.set_anchor(10)" "#$b\.set_keyboard_interactivity(0)" "#$b\.set_size(56, 56)" "#$b\.configure([0-9]*, 56, 56)"; do
  grep -q "$want" button.log || fail "the button never sent or got: $want"
done
assistant status --socket "$SERVICE" >/dev/null && fail "the button started the service before anyone asked"
grep -q 'feralos-assistant-balloon' button.log && fail "a balloon was shown before anyone asked"

# the service of this test has no model servers; in the product the first open starts it
assistant start --no-model-servers --idle-seconds 0 --socket "$SERVICE" >/dev/null
# 2. the key opens the balloon of the running button
assistant-window --toggle || fail "the key failed"
until_traced '"feralos-assistant-balloon")' "$BUTTON"
o=$(surface_of feralos-assistant-balloon)
until_traced "zwlr_layer_surface_v1#$o\.ack_configure" "$BUTTON"
for want in "#$o\.set_keyboard_interactivity(2)" "#$o\.set_size(440, 560)" "#$o\.set_anchor(10)"; do
  grep -q "$want" button.log || fail "the balloon never sent: $want"
done
until_front_ends "1 1" "$BUTTON"
# 3. the key again closes the balloon; the button and the conversation stay
assistant-window --toggle || fail "the second press failed"
until_traced "zwlr_layer_surface_v1#$o\.destroy()" "$BUTTON"
kill -0 "$BUTTON" 2>/dev/null || fail "the button ended with its balloon"
[ "$(front_ends)" = "1 1" ] || fail "the conversation did not stay: $(front_ends)"
# 4. a second button is not needed
assistant-window --button || fail "a second button did not end cleanly"
kill "$BUTTON"; wait "$BUTTON" 2>/dev/null || true
BUTTON=""
until [ "$(front_ends)" = "0 1" ]; do :; done

# 5. and 6. the overlay switched off
mkdir -p "$XDG_CONFIG_HOME/feralos-assistant"
echo 'overlay = off' >"$XDG_CONFIG_HOME/feralos-assistant/settings.conf"
WAYLAND_DEBUG=1 assistant-window --button >off.log 2>&1 || fail "the button did not end cleanly with the overlay off"
grep -q 'get_layer_surface' off.log && fail "a button was shown with the overlay off"
shown() { swaymsg -t get_tree -r | jq -e "[.. | objects | select(.app_id? == \"org.feralos.Assistant\")] | length == $1" >/dev/null; }
assistant-window --toggle >window.log 2>&1 &
WINDOW=$!
until shown 1; do
  kill -0 "$WINDOW" 2>/dev/null || { tail -n 5 window.log >&2; fail "the ordinary window ended before it was shown"; }
done
until_front_ends "1 1" "$WINDOW"
assistant-window --toggle || fail "the key failed with the overlay off"
wait "$WINDOW" || fail "the ordinary window did not end cleanly"
WINDOW=""
shown 0 || fail "the ordinary window is still shown"
echo "PASS: button alone, balloon by the key and closed again, overlay off: the key opens and closes the ordinary window"
