"""Bundle the web app into one HTML file that runs when opened from disk.

Usage: python scripts/web_standalone.py <app.wasm> <out.html>

<app.wasm> is cargo's wasm32 output (before wasm-bindgen). Browsers refuse to
load modules or fetch files next to a page opened from disk, so the page
carries everything: the wasm-bindgen glue as a classic script and the wasm
gzipped and base64-encoded, unpacked with the browser's DecompressionStream.
"""

import base64
import gzip
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = ROOT / "app/web/index.html"

LOADER = """<script id="inari-wasm" type="application/octet-stream">
__WASM__
  </script>
  <script>
__GLUE__
</script>
  <script>
    const canvas = document.getElementById("inari-canvas");
    // Inari uses right-click to enlarge cards; keep the browser menu out of the way.
    canvas.addEventListener("contextmenu", (event) => event.preventDefault());

    (async () => {
      const packed = Uint8Array.from(
        atob(document.getElementById("inari-wasm").textContent.trim()),
        (c) => c.charCodeAt(0),
      );
      const bytes = await new Response(
        new Blob([packed]).stream().pipeThrough(new DecompressionStream("gzip")),
      ).arrayBuffer();
      await wasm_bindgen({ module_or_path: bytes });
    })().catch((error) => {
      const loading = document.getElementById("inari-loading");
      if (loading) {
        loading.textContent = `Could not load Inari WebAssembly: ${error}`;
      }
      console.error(error);
    });
  </script>"""


def main() -> None:
    wasm_in, out = Path(sys.argv[1]), Path(sys.argv[2])
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(
            [
                "wasm-bindgen",
                "--target",
                "no-modules",
                "--no-typescript",
                "--out-dir",
                tmp,
                str(wasm_in),
            ],
            check=True,
        )
        if any(Path(tmp).glob("snippets")):
            sys.exit("the glue imports JS snippets, which a single file can't carry")
        glue = (Path(tmp) / "inari.js").read_text()
        wasm = (Path(tmp) / "inari_bg.wasm").read_bytes()

    # Text inside a <script> ends at the first "</script", whatever the JS means.
    glue = glue.replace("</script", "<\\/script")
    packed = base64.b64encode(gzip.compress(wasm, compresslevel=9, mtime=0)).decode()

    page, count = re.subn(
        r'<script type="module">.*?</script>',
        lambda _: LOADER.replace("__GLUE__", glue).replace("__WASM__", packed),
        TEMPLATE.read_text(),
        flags=re.DOTALL,
    )
    if count != 1:
        sys.exit(f"expected one module script in {TEMPLATE}, found {count}")
    # The downloadable file includes no external install metadata or icons.
    page = re.sub(r'  <link rel="(?:manifest|apple-touch-icon)" [^>]*>\n', "", page)
    out.write_text(page)
    print(f"{out} ({out.stat().st_size / 1e6:.1f} MB)")


if __name__ == "__main__":
    main()
