# Writes a text to each file: <file> <text> <file> <text>. A file without a text goes. The last
# are the settings, which Zellij reads again as soon as they change.
set -e
while [ $# -gt 0 ]; do
  if [ -n "$2" ]; then
    mkdir -p "${1%/*}"
    # It can be a link. Zellij must never see half of it.
    file=$(readlink -f "$1")
    if [ -e "$file" ]; then cp -p "$file" "$file.new"; fi
    printf '%s' "$2" >"$file.new"
    mv "$file.new" "$file"
  else
    rm -f "$1"
  fi
  shift 2
done
