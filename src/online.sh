# What people publish on ThemeSpace with the words in $1. It sends only those.
command -v curl >/dev/null || { echo "This needs curl, which isn't installed." >&2; exit 1; }
# An older curl only knows the limit if the server says how much there is.
curl -fsSL --max-time 15 --max-filesize 4000000 --proto =https,http --get --data-urlencode "q=$1" \
  "${THEMESPACE_SERVER:-https://themespace.app}/api/plugins/zellij/themes" 2>/dev/null | head -c 4000000
