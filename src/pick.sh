# Asks the hub to put on theme $2, for mode $3. 3 is that there's no hub, or that it doesn't have Zellij.
# What was picked without it, in $1, is over then.
program=$(cat "${XDG_DATA_HOME:-$HOME/.local/share}/themespace/program" 2>/dev/null) || exit 3
[ -x "$program" ] || exit 3
"$program" pick --app zellij "$2" --mode "$3" && rm -f "$1"
