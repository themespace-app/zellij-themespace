#!/bin/sh
# Tries the plugin in the real Zellij, in a home of its own: tests/run.sh [zellij]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
# In two halves at the same time, each in a Zellij and a home of its own.
if [ -z "${HALF:-}" ]; then
  HALF=1 sh "$0" "$@" &
  failed=0
  HALF=2 sh "$0" "$@" || failed=1
  wait $! || failed=1
  exit $failed
fi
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
# Nothing here can reach the real website. This one is on this computer.
export http_proxy=http://127.0.0.1:1 https_proxy=http://127.0.0.1:1 no_proxy=127.0.0.1
python3 "$here/tests/site.py" "$home" "$here/data/themes.tsv" >"$home/port" &
site=$!
export TERM=xterm-256color COLORTERM=truecolor TMUX_TMPDIR="$home"
export ZELLIJ_SOCKET_DIR="$home/s"
unset ZELLIJ ZELLIJ_SESSION_NAME ZELLIJ_PANE_ID ZELLIJ_CONFIG_DIR ZELLIJ_CONFIG_FILE
config="$XDG_CONFIG_HOME/zellij"
state="$XDG_STATE_HOME/themespace/zellij.json"
stop() { "$app" kill-all-sessions --yes >/dev/null 2>&1 || true; }
trap 'kill $site; stop; tmux kill-server 2>/dev/null || true; sleep 0.3; rm -rf "$home" || true' EXIT
until_so "no website" [ -s "$home/port" ]
online="http://127.0.0.1:$(cat "$home/port")" offline=http://127.0.0.1:1
server=$offline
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
  tmux respawn-pane -k -c "$home" "THEMESPACE_SERVER=$server '$app' --session t$((n = ${n:-0} + 1))"
  tries=300 until_so "Zellij didn't start" shows "PANE"
}
closed() { until_so "still open" hides "Enter puts on"; }
key() { tmux send-keys "$@"; sleep 0.3; }
# Whether a row of the list starts with this, or is empty, without its colors and whatever the space in it is.
at() {
  now=$(tmux capture-pane -p | sed '1,/▏/d' | awk -F'│' 'NF > 2 { print $(NF - 1) }' | sed 's/█//g; s/  */ /g; s/^ //; s/ $//' | sed -n "$1p")
  case $now in "$2"*) [ -n "$2" ] || [ -z "$now" ] ;; *) false ;; esac
}
row_is() { until_so "row $1 isn't \"$2\"" at "$1" "$2"; }
# Goes to a tab, by how many are between.
tab() { for _ in $(seq "$1"); do tmux send-keys Tab; done; sleep 0.3; }
# Whether the open tab is filled: its name has the color of the theme and one behind it.
is_open() { tmux capture-pane -pe | grep -qE "48;2;[0-9;]*m $1 "; }
# With LOOK=<folder>, leaves what the screen looks like there.
look() { [ -z "${LOOK:-}" ] || { sleep 0.5; tmux capture-pane -pe >"$LOOK/$1"; }; }
# What no mode but the locked one lacks.
is_free() { shows "<p> PANE"; }
menu() { tmux send-keys M-t; tries=150 until_so "no list" shows "Enter puts on"; }
pick() { menu; tmux send-keys -l "$1"; until_so "not found: $1" hides "Comfy"; sleep 0.3; tmux send-keys Enter; until_so "still open" hides "Enter puts on"; }

if [ "$HALF" = 1 ]; then

step "nothing changes until a pick"
n=0; start; until_so "theirs isn't on" colored "18;52;86"
# Zellij asks once whether it may.
tmux send-keys M-t; tries=150 until_so "it doesn't ask" shows "(y/n)"; tmux send-keys y; until_so "no list" shows "Enter puts on"
shows "installed" || fail "one that was installed isn't there"
hides "My own settings" || fail "there's nothing to go back from"
look all
tmux send-keys Escape; until_so "still open" hides "Enter puts on"
until_so "Zellij's keys don't work again" is_free
cmp "$config/config.kdl" "$home/before" || fail "listing changed something"

step "a pick puts it on"
pick dracula; until_so "not put on" colored "189;147;249"

step "it stays when Zellij starts again"
start; until_so "not kept" colored "189;147;249"

step "one for light mode leaves the dark one"
menu; shows "● Dracula" || fail "it isn't marked"
tmux send-keys C-l; until_so "no mode" shows "Ctrl+L: light"; until_so "no mode" hides "light and dark"
hides "installed" || fail "one that was installed is for a mode"
tmux send-keys -l catppuccin; until_so "not found" hides "Comfy"; tmux send-keys Enter; until_so "still open" hides "Enter puts on"
grep -q "239 241 245" "$config/themes/themespace-light.kdl" || fail "the light one isn't there"
sleep 0.5; colored "189;147;249" || fail "the dark one is gone"

step "another, when one of ours is on"
pick nord; until_so "not put on" colored "136;192;208"

step "one that was installed, one it came with, and the way back"
pick mine; until_so "not put on" colored "18;52;86"
pick "retro-wave"; grep -q '^theme "retro-wave"' "$config/config.kdl" || fail "not put on"
# Zellij can miss a change that comes right after another.
until_so "not put on" colored "255;153;0"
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
tmux capture-pane -p | grep -qE "│ All  Mine +│" && hides "Ctrl+O" || fail "an older hub has no favorites, and nothing online"
tmux send-keys -l "from the"; sleep 0.5; tmux send-keys Enter; until_so "still open" hides "Enter puts on"
grep -qx "pick --app zellij x --mode both" "$home/asked" || fail "not asked"
[ ! -e "$state" ] || fail "the old pick is kept"

step "a hub of today keeps favorites, imports and looks online"
cat >"$hub" <<'END'
#!/bin/sh
[ "$*" = "pick --app zellij --json" ] || printf '%s|' "$@" >>"$HOME/told"
colors='{"background":"#010203","foreground":"#ffffff","surface":"#111111","hover":"#222222","muted":"#888888","accent":"#ff00ff","syntaxString":"#00ff00","syntaxKeyword":"#0000ff","syntaxNumber":"#ff0000"}'
one() { printf '{"id":"%s","name":"%s","official":%s,"mine":%s,"light":null,"dark":%s}' "$1" "$2" "$3" "$4" "$colors"; }
case "$4 $5" in
  "--json ") echo "{\"others\":[\"Zed\"],\"light\":null,\"dark\":\"worn\",\"favorites\":[\"x\"],\"collections\":[{\"name\":\"Classics\",\"themes\":[\"x\"]}],\"themes\":[$(one worn Worn true false),$(one other Other true false),$(one own Own false true),$(one x "From the hub" true false)]}" ;;
  "--online --json") case $7 in
    "") echo "{\"themes\":[$(one k7m2qx9a Moss false false),$(one "-x; touch $HOME/broken-out" Bad false false),$(one x "From the hub" true false)]}" ;;
    --star) echo "{\"themes\":[$(one kqmxhtzr Fern false false)]}" ;;
    *) echo "ThemeSpace couldn't be reached." >&2; exit 1 ;;
  esac ;;
  "--import --json") [ "$7" = --json ] && { echo "No such code." >&2; exit 1; }; echo "{\"themes\":[$(one kqmxhtzr Fern false true)]}" ;;
esac
exit 0
END
menu
row_is 1 "● Worn"; row_is 2 "From the hub ★"; row_is 3 "mine installed"; row_is 4 "Own"; row_is 5 "Other"
tab 2; row_is 2 "Own"; key Down; hides "Ctrl+X" || fail "the hub can't be asked that"
tab 3; until_so "no collections" shows "Classics  1 theme"; key Enter; row_is 1 "From the hub ★"; key Escape
[ ! -e "$home/told" ] || fail "somebody was asked"
key BTab; until_so "nothing came" shows "Moss"; row_is 2 ""
key C-f; until_so "no star" shows "★"
tmux send-keys -l -- "--star"; until_so "not found" shows "Fern"
tmux send-keys -l "x"; until_so "it doesn't say why" shows "ThemeSpace couldn't be reached."; key Escape
key C-o; tmux send-keys -l -- "--json"; key Enter; until_so "it doesn't say why" shows "No such code."
key C-o; tmux send-keys -l "kqmx-htzr"; key Enter; until_so "not in Mine" is_open Mine; row_is 1 "Fern"
p="pick|--app|zellij"
same "$(cat "$home/told")" "$p|--online|--json|--||$p|--star|--|k7m2qx9a|$p|--online|--json|--|--star|$p|--online|--json|--|--starx|$p|--import|--json|--|--json|$p|--import|--json|--|kqmx-htzr|"
key Escape; closed
[ ! -e "$home/broken-out" ] || fail "an ID ran"

step "a hub without Zellij, none, and one that fails"
printf '#!/bin/sh\nexit 3\n' >"$hub"; pick nord; until_so "not put on" colored "136;192;208"
rm "$hub"; pick dracula; until_so "not put on" colored "189;147;249"
printf '#!/bin/sh\necho "It broke." >&2; exit 1\n' >"$hub"; chmod +x "$hub"
tmux send-keys M-t; until_so "it says nothing" shows "It broke."

else

step "its tabs"
n=0; server=$online; start
tmux send-keys M-t; tries=150 until_so "it doesn't ask" shows "(y/n)"; tmux send-keys y; until_so "no list" shows "Enter puts on"
until_so "the open tab isn't filled" is_open All
tab 1; until_so "no Favorites" is_open Favorites
until_so "it doesn't say how to have a favorite" shows "Press Ctrl+F on a theme"
tab 1; row_is 1 "mine installed"; row_is 2 ""
tab 1; until_so "no Official" is_open Official; until_so "Official isn't ThemeSpace's" shows " 661 "
tmux send-keys -l nord; until_so "it doesn't say how many were found" shows " of 661"; row_is 1 "Nord"
key C-f; until_so "no star" shows "★"
tab 3; until_so "All isn't after the last one" is_open All; row_is 1 "Nord ★"; until_so "the search didn't stay" shows "› nord"
key Escape; until_so "it's still searching" hides "› nord"
key BTab; until_so "no Collections" is_open Collections; look collections
until_so "it doesn't say how many it has" shows "Classics  16 themes"
key Enter; until_so "a collection doesn't open" shows "Classics ›"; row_is 1 "Dracula"; until_so "it has others too" shows " 16 "
key Escape; until_so "no way back" shows "Classics  16"
key Escape; until_so "still open" is_free
[ ! -e "$home/asked" ] || fail "somebody was asked"
start; menu
row_is 1 "Nord ★"; tab 1; row_is 1 "Nord ★"; row_is 2 ""
key C-f; until_so "it's still a favorite" shows "Press Ctrl+F"; key Escape; closed

step "Zellij's keys come back when something else is in front"
menu; until_so "it isn't locked" hides "<p> PANE"
"$app" --session "t$n" action toggle-floating-panes; until_so "it's still locked" is_free
tmux send-keys M-t; until_so "it isn't there" shows "Enter puts on"; until_so "it isn't locked" hides "<p> PANE"
key Escape; closed

step "what people publish"
menu; tab 4; until_so "nothing came" shows "Moss"
until_so "no Community" is_open Community; look community
row_is 1 "Moss"; row_is 2 "Sly\"'\$(touch"; row_is 3 ""
same "$(cat "$home/asked")" "/api/plugins/zellij/themes?q="
tmux send-keys -l "moss & co"; until_so "it isn't searched there" grep -qF "?q=moss+%26+co" "$home/asked"
row_is 1 "Moss"; row_is 2 ""
key C-f; until_so "no star" shows "★"
key Escape; row_is 2 "Sly"
tmux send-keys -l nord; until_so "the plugin's own is someone's" shows "Nobody has published a theme by that name"
key Escape; row_is 2 "Sly"; key Down; tmux send-keys C-f Escape; closed

step "importing"
menu; tab 4; until_so "nothing came" shows "Moss"
key C-o; tmux send-keys -l "not a code"; key Enter; until_so "no reason" shows "That isn't a theme's code or link."
key C-o; tmux send-keys -l "BCDFG"; key Enter; until_so "no reason" shows "No theme you can open has the code BCDFG."
grep -qx "/api/plugins/zellij/themes?q=BCDFG" "$home/asked" || fail "not asked"
printf 'https://themespace.app/themes/kqmx-htzr?x=1\nk7m2-qx9a\n' | tmux load-buffer -
key C-o; tmux paste-buffer -p; until_so "not pasted" shows "k7m2-qx9a"; key Enter
until_so "not in Mine" is_open Mine; until_so "only one came" shows " Moss"; until_so "no Fern" shows " Fern"
until_so "it doesn't say how to take it out" shows "Ctrl+X remove"
# A star there leaves it in Mine.
tab 2; row_is 1 "Moss"; key C-f; key C-f; until_so "no star" shows "★"; tab 4; until_so "not in Mine" is_open Mine
tmux send-keys -l fern; row_is 2 ""; tmux send-keys Enter; closed
# The bar has its color for a tab.
until_so "not put on" colored "160;176;192"
grep -q "^            background 10 11 12" "$config/themes/themespace-dark.kdl" || fail "not in its colors"

step "all of it works without internet"
server=$offline; start; until_so "not kept" colored "160;176;192"
menu; row_is 1 "● Fern"
tab 1; until_so "a favorite is gone" shows "Moss"; until_so "a favorite is gone" shows "Sly"
tab 3; until_so "it doesn't say so" shows "Couldn't reach ThemeSpace. Press Enter"
key Enter; until_so "it doesn't try again" shows "Couldn't reach ThemeSpace. Press Enter"
key C-o; tmux send-keys -l "kqmx-htzr"; key Enter; until_so "no reason" shows "Couldn't reach ThemeSpace."
tab 4; until_so "no Mine" is_open Mine; until_so "the other one is gone" shows "Moss"; tmux send-keys -l fern; row_is 1 "● Fern"; row_is 2 ""
key C-x; until_so "it's still in Mine" hides "Fern"; key Escape; key Escape; closed
menu; tmux send-keys -l sly; row_is 1 "Sly"; row_is 2 ""; tmux send-keys Enter; closed
until_so "not put on" grep -q "^            background 16 17 18" "$config/themes/themespace-dark.kdl"
start; until_so "not kept" colored "160;176;192"
menu; row_is 2 "● Sly"; tmux send-keys -l dracula; row_is 1 "Dracula"; tmux send-keys Enter; closed
until_so "not put on" colored "189;147;249"
menu; row_is 1 "● Dracula"; hides Fern || fail "it's kept, with nothing to keep it for"; key Escape; closed
[ ! -e "$home/broken-out" ] || fail "a theme's name ran"

fi
echo "All of half $HALF passed, in $("$app" --version)."
