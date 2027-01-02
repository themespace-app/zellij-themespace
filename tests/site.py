"""A stand-in for themespace.app on this computer: tests/site.py <folder> <themes.tsv>. It prints its
port, and writes what it's asked to <folder>/asked."""
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlparse

folder, table = sys.argv[1:3]
with open(table, encoding="utf-8") as file:
    first, *rows = file.read().splitlines()
names = ["brandNew"] + first.split("\t")[0].split(" ")
carried = [row.split("\t") for row in rows]


def row(id, name, back, collections=""):
    """Dark only, with a color this plugin doesn't know yet before the others."""
    half = "ffffff" + "".join({"background": back, "foreground": "f0f0f0"}.get(name, "a0b0c0") for name in names[1:])
    return "\t".join([id, name, "", half, "6", collections])


bad = f"{folder}/broken-out"
moss, fern = row("K7M2QX9A", "Moss", "0b1a12"), row("KQMXHTZR", "Fern", "0a0b0c")
# Its name may be shown, as it's written and no more than that.
sly = row("BCDFGHJK", f"Sly\"'$(touch {bad})`touch {bad}`#(touch {bad})<b>&\\1{{{{accent}}}}%s\x1b[2J", "101112")
never = [
    row("../../x", "A path", "000000"),
    row(f"x';touch {bad};'", "A command", "000000"),
    row("x\" ; kill", "Two words", "000000"),
    row("BADCQL9R", "No hex", "zzzzzz"),
    "\t".join(["SHQRTCDF", "Short", "", "00", "6", ""]),
    "\t".join(["SHQRTCDG", "Nothing in it", "", "", "6", ""]),
    "no",
]
nord = next("\t".join([id, name, "", "ffffff" + dark, *rest]) for id, name, _, dark, *rest in carried if id == "nord")


class Site(BaseHTTPRequestHandler):
    def do_GET(self):
        with open(folder + "/asked", "a", encoding="utf-8") as file:
            file.write(self.path + "\n")
        words = parse_qs(urlparse(self.path).query).get("q", [""])[0].strip()
        if words == "":
            found = [*never, moss, sly]
        elif words.lower() in "moss & co":
            found = [moss]
        else:
            found = {"KQMXHTZR": [fern], "K7M2QX9A": [moss], "nord": [nord]}.get(words.replace("-", "") if words != "nord" else words, [])
        body = "\n".join([" ".join(names) + "\t", *found, ""]).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = HTTPServer(("127.0.0.1", 0), Site)
print(server.server_port, flush=True)
server.serve_forever()
