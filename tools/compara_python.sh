#!/usr/bin/env bash
# Compara el kit que sale de Rust con el de la versión de Python (`src/auto_sample`), la referencia: golpes, samples y
# Drum Rack. Solo pueden cambiar las rutas, los tamaños y las fechas de los archivos.
# uso: tools/compara_python.sh CARPETA_CON_PISTAS
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
take=$(cd "$1" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cargo build --release -q -p auto-sample-harness 2>/dev/null
.venv/bin/auto-sample "$take" --out "$tmp/py" >/dev/null & py=$!
target/release/toma rack "$take" --out "$tmp/rs" >/dev/null & rs=$!
wait $py; wait $rs
.venv/bin/python - "$(dirname "$(find "$tmp/py" -name '*.adg')")" "$(dirname "$(find "$tmp/rs" -name '*.adg')")" <<'PY'
import json, sys
from collections import Counter
from pathlib import Path
import numpy as np, soundfile as sf
from auto_sample.ableton import inspect
from auto_sample.ableton.xmltools import read_preset

A, B = map(Path, sys.argv[1:3])  # Python, Rust
wa, wb = ({p.relative_to(k / "Samples") for p in (k / "Samples").rglob("*.wav")} for k in (A, B))
bad, worst = len(wa ^ wb), 0.0
for w in wa & wb:
    a, b = (sf.read(k / "Samples" / w, always_2d=True)[0] for k in (A, B))
    if a.shape != b.shape or sf.info(A / "Samples" / w).subtype != sf.info(B / "Samples" / w).subtype:
        bad += 1
    else:
        worst = max(worst, np.abs(a - b).max() * 2**23)
print(f"samples: {len(wa)} y {len(wb)}, {bad} distintos, diferencia máxima {worst:.0f} LSB a 24 bits")
ja, jb = (json.loads((k / "Samples/kit.json").read_text())["hits"] for k in (A, B))
key = lambda h: (h["status"], h["velocity"], h["time_s"])
off = sum(key(x) != key(y) for p in ja for x, y in zip(ja[p], jb[p])) + sum(abs(len(ja[p]) - len(jb[p])) for p in ja)
print(f"golpes: {sum(map(len, ja.values()))}, {off} distintos")
def flat(n, path=""):
    path += "/" + n.tag
    yield path, sorted(n.attrib.items()), (n.text or "").strip()
    for c in n:
        yield from flat(c, path)
ra, rb = (list(flat(read_preset(next(k.glob("*.adg"))))) for k in (A, B))
diff = Counter(x[0].split("/")[-1] for x, y in zip(ra, rb) if x != y)
print(f"Drum Rack: {len(ra)} y {len(rb)} nodos, cambian {dict(diff)}")
problems = inspect.check(next(B.glob("*.adg")))
print("comprobaciones:", problems or "ninguna pega")
ok = not bad and worst <= 1 and not off and len(ra) == len(rb) and set(diff) <= {"Path", "RelativePath", "OriginalFileSize", "LastModDate"} and not problems
print("igual que Python" if ok else "NO es igual")
sys.exit(not ok)
PY
