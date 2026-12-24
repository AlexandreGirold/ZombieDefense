#!/bin/sh
# Builds web/dist/ (served over http) and web/dist/single.html (opens from file://).
# --features coop builds the two-player game instead: web/dist-coop/last-block-two-players.py,
# one file holding the host program and the game.
# Extra arguments go to cargo, e.g. --target-dir DIR.
set -eu
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown --config 'profile.release.strip=true' "$@"
python3 -I - "$@" <<'PY'
import base64, gzip, json, os, pathlib, shutil, subprocess, sys
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version=1"]))
target = meta["target_directory"]
args = sys.argv[1:]
for i, a in enumerate(args):
    if a == "--target-dir": target = args[i + 1]
    elif a.startswith("--target-dir="): target = a.split("=", 1)[1]
# gl.js from the exact miniquad version in Cargo.lock
miniquad = next(p for p in meta["packages"] if p["name"] == "miniquad")
js = pathlib.Path(miniquad["manifest_path"]).parent / "js/gl.js"
wasm = pathlib.Path(target) / "wasm32-unknown-unknown/release/zombiedefense.wasm"
coop = any("coop" in a for a in args)
dist = pathlib.Path("web/dist-coop" if coop else "web/dist"); dist.mkdir(parents=True, exist_ok=True)
shutil.copy("web/index.html", dist)
shutil.copy(js, dist / "mq_js_bundle.js")
quad_snd = next(p for p in meta["packages"] if p["name"] == "quad-snd")
audio = pathlib.Path(quad_snd["manifest_path"]).parent / "js/audio.js"
shutil.copy(audio, dist / "audio.js")
shutil.copy(wasm, dist)

def swap(s, old, new):
    assert s.count(old) == 1, "marker missing in web/index.html: " + old
    return s.replace(old, new)

code = js.read_text()
assert "</script" not in code.lower()
html = pathlib.Path("web/index.html").read_text()
html = swap(html, '<script src="mq_js_bundle.js"></script>', "<script>\n" + code + "</script>")
html = swap(html, '<script src="audio.js"></script>', "<script>\n" + audio.read_text() + "</script>")
if coop:
    html = swap(html, 'load("zombiedefense.wasm");', pathlib.Path("web/net.js").read_text() + '  load("zombiedefense.wasm");')
# hand miniquad's fetch() the embedded bytes, so nothing is requested at all
# gzipped, or the page is past 14 MB; the browser unpacks it as it compiles
b64 = base64.b64encode(gzip.compress(wasm.read_bytes(), 9, mtime=0)).decode()
html = swap(html, 'load("zombiedefense.wasm");', '''var bytes = Uint8Array.from(atob("%s"), function (c) { return c.charCodeAt(0); });
  window.fetch = function () {
    var wasm = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
    return Promise.resolve(new Response(wasm, { headers: { "Content-Type": "application/wasm" } }));
  };
  load("zombiedefense.wasm");''' % b64)
(dist / "single.html").write_text(html)
if coop:
    page = base64.b64encode(gzip.compress(html.encode(), 9, mtime=0)).decode()
    host = swap(pathlib.Path("tools/host.py").read_text(), "PAGE = None", 'PAGE = "%s"' % page)
    (dist / "last-block-two-players.py").write_text(host)
    for f in dist.iterdir():
        if f.suffix != ".py": f.unlink()
for f in sorted(dist.iterdir()): print(f"{os.path.getsize(f):>10}  {f}")
PY
