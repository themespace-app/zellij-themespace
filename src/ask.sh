# Asks the hub, with what's given. 3 is that there's no hub, or that it doesn't have Zellij.
program=$(cat "${XDG_DATA_HOME:-$HOME/.local/share}/themespace/program" 2>/dev/null) || exit 3
[ -x "$program" ] || exit 3
exec "$program" pick --app zellij "$@"
