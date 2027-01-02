# What's in Zellij's settings, what was picked, the themes someone put there, those they starred or
# imported, and what the hub says, one after another. $1 is the settings file, if Zellij said which.
folder="${ZELLIJ_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/zellij}"
settings="${1:-${ZELLIJ_CONFIG_FILE:-$folder/config.kdl}}"
state="${XDG_STATE_HOME:-$HOME/.local/state}/themespace/zellij.json"
next() { printf '\036'; }
printf '%s' "$settings"; next
printf '%s' "$state"; next
if [ -e "$settings" ]; then echo; cat "$settings"; fi; next
cat "$state" 2>/dev/null; next
cat "${settings%/*}"/themes/*.kdl 2>/dev/null; next
cat "${state%.json}-library.json" 2>/dev/null; next
program=$(cat "${XDG_DATA_HOME:-$HOME/.local/share}/themespace/program" 2>/dev/null) || exit 0
[ -x "$program" ] || exit 0
"$program" pick --app zellij --json
code=$?
[ "$code" = 3 ] || exit "$code"
