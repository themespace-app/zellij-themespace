#!/bin/sh
# Tries the plugin in the real Zellij, in a home of its own: tests/run.sh [zellij]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
home=$(mktemp -d)
export HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share" XDG_STATE_HOME="$home/.local/state" XDG_CACHE_HOME="$home/.cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME/themespace"
hub="$home/hub"
step() { echo "- $1"; }
fail() { tmux capture-pane -p >&2 || true; echo "FAILED: $1" >&2; exit 1; }
same() { [ "$1" = "$2" ] || fail "\"$1\" is not \"$2\""; }
# Up to 5 seconds, or `tries` tenths of one, for what an app does in its own time.
until_so() {
  what=$1; shift
  for _ in $(seq "${tries:-50}"); do if "$@"; then return; fi; sleep 0.1; done
  fail "$what"
}
app=$(readlink -f "$(command -v "${1:-zellij}")")
unset TMUX
export TERM=xterm-256color COLORTERM=truecolor TMUX_TMPDIR="$home"
export ZELLIJ_SOCKET_DIR="$home/s"
unset ZELLIJ ZELLIJ_SESSION_NAME ZELLIJ_PANE_ID ZELLIJ_CONFIG_DIR ZELLIJ_CONFIG_FILE
config="$XDG_CONFIG_HOME/zellij"
state="$XDG_STATE_HOME/themespace/zellij.json"
stop() { "$app" kill-all-sessions --yes >/dev/null 2>&1 || true; }
trap 'stop; tmux kill-server 2>/dev/null || true; sleep 0.3; rm -rf "$home" || true' EXIT
tmux -f /dev/null new-session -d -x 110 -y 36 "sleep 1000"
tmux set -g remain-on-exit on; tmux set -g escape-time 10; tmux set -ga terminal-features ",*:RGB"
shows() { tmux capture-pane -p | grep -qF "$1"; }
hides() { ! shows "$1"; }
# A color as the terminal is told, behind the text or in it.
colored() { tmux capture-pane -pe | grep -qE "[34]8;2;$1"; }
uncolored() { ! colored "$1"; }
mkdir -p "$config/themes"
cp "$here/themespace.wasm" "$config/"
# One that was installed: any of ours, in one color.
awk '{ gsub(/\{\{[^}]*\|words\}\}/, "18 52 86"); sub(/themespace \{/, "mine {"); print }' "$here/data/theme.kdl" >"$config/themes/mine.kdl"
cat >"$config/config.kdl" <<'END'
// Mine
show_startup_tips false
show_release_notes false
show_setup_screen false
theme "mine"
keybinds {
    shared_except "locked" {
        bind "Alt t" {
            LaunchOrFocusPlugin "file:~/.config/zellij/themespace.wasm" {
                floating true
                move_to_focused_tab true
            }
        }
    }
}
END
cp "$config/config.kdl" "$home/before"
start() {
  stop
  tmux respawn-pane -k -c "$home" "'$app' --session t$((n = ${n:-0} + 1))"
  tries=300 until_so "Zellij didn't start" shows "PANE"
}
menu() { tmux send-keys M-t; tries=150 until_so "no list" shows "Enter puts on"; }
pick() { menu; tmux send-keys -l "$1"; until_so "not found: $1" hides "Comfy"; sleep 0.3; tmux send-keys Enter; until_so "still open" hides "Enter puts on"; }

step "nothing changes until a pick"
n=0; start; until_so "theirs isn't on" colored "18;52;86"
# Zellij asks once whether it may.
tmux send-keys M-t; tries=150 until_so "it doesn't ask" shows "(y/n)"; tmux send-keys y; until_so "no list" shows "Enter puts on"
shows "installed" || fail "one that was installed isn't there"
hides "My own settings" || fail "there's nothing to go back from"
[ -z "${LOOK:-}" ] || tmux capture-pane -pe >"$LOOK"
tmux send-keys Escape; until_so "still open" hides "Enter puts on"
cmp "$config/config.kdl" "$home/before" || fail "listing changed something"

step "a pick puts it on"
pick dracula; until_so "not put on" colored "189;147;249"

step "it stays when Zellij starts again"
start; until_so "not kept" colored "189;147;249"

step "one for light mode leaves the dark one"
menu; shows "● Dracula" || fail "it isn't marked"
tmux send-keys Tab; until_so "no mode" shows "Tab: for light"; until_so "no mode" hides "light and dark"
hides "installed" || fail "one that was installed is for a mode"
tmux send-keys -l catppuccin; until_so "not found" hides "Comfy"; tmux send-keys Enter; until_so "still open" hides "Enter puts on"
grep -q "239 241 245" "$config/themes/themespace-light.kdl" || fail "the light one isn't there"
sleep 0.5; colored "189;147;249" || fail "the dark one is gone"

step "another, when one of ours is on"
pick nord; until_so "not put on" colored "136;192;208"

step "one that was installed, one it came with, and the way back"
pick mine; until_so "not put on" colored "18;52;86"
pick "retro-wave"; grep -q '^theme "retro-wave"' "$config/config.kdl" || fail "not put on"
pick "my own"; cmp "$config/config.kdl" "$home/before" || fail "their settings aren't as they were"
until_so "not back" colored "18;52;86"
pick dracula; until_so "not put on" colored "189;147;249"
echo "mouse_mode false" >>"$config/config.kdl"
pick "my own"; until_so "not back" colored "18;52;86"
grep -q "mouse_mode false" "$config/config.kdl" || fail "what they changed since is gone"

step "with the hub, it's the hub's"
pick dracula; until_so "not put on" colored "189;147;249"
cat >"$hub" <<'END'
#!/bin/sh
echo "$*" >>"$HOME/asked"
[ "$4" = --json ] && echo '{"others":["Zed"],"light":null,"dark":null,"themes":[{"id":"x","name":"From the hub","light":null,"dark":{"background":"#010203","foreground":"#ffffff","surface":"#111111","hover":"#222222","muted":"#888888","accent":"#ff00ff","syntaxString":"#00ff00","syntaxKeyword":"#0000ff","syntaxNumber":"#ff0000"}}]}'
exit 0
END
sed "s/mine {/themespace-hub-dark {/" "$config/themes/mine.kdl" >"$config/themes/themespace-hub-dark.kdl"
chmod +x "$hub"; echo "$hub" >"$XDG_DATA_HOME/themespace/program"
menu
shows "Also changes Zed" || fail "it doesn't say what else changes"
hides Comfy || fail "the plugin's own themes are there too"
hides themespace-hub || fail "the hub's own file is there"
tmux send-keys -l "from the"; sleep 0.5; tmux send-keys Enter; until_so "still open" hides "Enter puts on"
grep -qx "pick --app zellij x --mode both" "$home/asked" || fail "not asked"
[ ! -e "$state" ] || fail "the old pick is kept"

step "a hub without Zellij, none, and one that fails"
printf '#!/bin/sh\nexit 3\n' >"$hub"; pick nord; until_so "not put on" colored "136;192;208"
rm "$hub"; pick dracula; until_so "not put on" colored "189;147;249"
printf '#!/bin/sh\necho "It broke." >&2; exit 1\n' >"$hub"; chmod +x "$hub"
tmux send-keys M-t; until_so "it says nothing" shows "It broke."
echo "All passed, in $("$app" --version)."
