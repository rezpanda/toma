#!/usr/bin/env bash
# Genera LICENCIAS.txt: los avisos de terceros que tienen que ir con el plugin (crates enlazados en macOS, biblioteca
# estándar de Rust, clap-wrapper, SDK de VST3, CLAP y AU, y letras). Sin red. No dice nada de la licencia del propio plugin.
# Falla si algo obliga a abrir el código, no declara licencia, tiene una desconocida o le falta el texto; avisa de MPL-2.0.
# uso: tools/licencias.sh [archivo]    (por defecto target/LICENCIAS.txt)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
CRATE=auto-sample NAME="Toma"
out=${1:-target/LICENCIAS.txt}
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
# el árbol, con las features con las que se compila de verdad; los datos de cada crate, de metadata
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo tree --locked --offline -p "$CRATE" -e normal --target "$t" --prefix none -f '{p}'
done > "$w/arbol"
cargo metadata --locked --offline --format-version 1 > "$w/metadata"
python3 -I - "$NAME" "$out" "$w/arbol" "$w/metadata" "$(rustc --print sysroot)" "$(rustc -V)" <<'PY'
import glob, html, json, os, re, sys

nombre, salida, arbol, metadata, sysroot, rustc = sys.argv[1:]
raiz = os.getcwd()
errores, avisos = [], []
lee = lambda f: open(f, encoding="utf-8", errors="replace").read()

# --- licencias (SPDX) ---
PERMISIVAS = {"MIT", "Apache-2.0", "ISC", "Zlib", "0BSD", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause",
              "BlueOak-1.0.0", "Unlicense", "Unicode-3.0", "Unicode-DFS-2016", "BSL-1.0", "CC0-1.0", "OFL-1.1", "Ubuntu-font-1.0"}
ORDEN = ["MIT", "ISC", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0"]  # la que se elige cuando hay varias
# palabras con las que los crates nombran el archivo de cada una
ARCHIVO = {"MIT": "MIT", "Apache-2.0": "APACHE", "ISC": "ISC", "Zlib": "ZLIB", "0BSD": "0BSD", "BSD-1-Clause": "BSD",
           "BSD-2-Clause": "BSD", "BSD-3-Clause": "BSD", "BlueOak-1.0.0": "BLUEOAK", "Unlicense": "UNLICENSE",
           "Unicode-3.0": "UNICODE", "Unicode-DFS-2016": "UNICODE", "BSL-1.0": "BOOST", "CC0-1.0": "CC0"}

def nota(ids):
    """0: permisivas; 1: MPL (por archivo); 2: obliga a abrir el código o no se conoce."""
    return max((0 if i in PERMISIVAS else 1 if i == "MPL-2.0" else 2) for i in ids)

def elige(expr):
    """De una expresión SPDX, las licencias que se aplican: en cada OR, la rama más permisiva."""
    t = re.findall(r"\(|\)|[^\s()]+", expr.replace("/", " OR "))
    def o():
        r = [y()]
        while t and t[0].upper() == "OR": t.pop(0); r.append(y())
        return min(r, key=lambda s: (nota(s), min(ORDEN.index(i) if i in ORDEN else 99 for i in s)))
    def y():
        r = atomo()
        while t and t[0].upper() == "AND": t.pop(0); r = r | atomo()
        return r
    def atomo():
        x = t.pop(0)
        if x == "(":
            r = o(); t.pop(0); return r
        if t and t[0].upper() == "WITH": t.pop(0); t.pop(0)  # las excepciones solo dan más permisos
        return frozenset([x])
    r = o()
    if t: raise ValueError(expr)
    return r

# --- crates ---
FALTAN = {}  # textos que el crate no trae: tools/licencias/LEEME.txt
for c in "ecolor egui egui_glow emath epaint epaint_default_fonts".split(): FALTAN[c] = "egui"
for c in "objc-sys objc2 objc2-app-kit objc2-core-foundation objc2-foundation objc2-encode block2".split(): FALTAN[c] = "objc2"
FALTAN.update({"block": "ssheldon", "dispatch": "ssheldon", "malloc_buf": "malloc_buf", "profiling": "profiling"})
ES_TEXTO = re.compile(r"(li[cs]en[cs]e|copying|notice|copyright|unlicense|third.?party)", re.I)

def archivos(d):
    r = []
    for f in sorted(os.listdir(d)):
        p = os.path.join(d, f)
        if not ES_TEXTO.match(f) or f.endswith((".rs", ".html")): continue
        r += sorted(q for q in glob.glob(p + "/**", recursive=True) if os.path.isfile(q)) if os.path.isdir(p) else [p]
    return r

def textos(p, usa):
    d, n = os.path.dirname(p["manifest_path"]), p["name"]
    fs = archivos(d)
    if n in ("nih_plug_derive",): fs = archivos(os.path.dirname(d))
    if n in FALTAN and not fs: fs = [f"{raiz}/tools/licencias/{FALTAN[n]}.txt"]
    if n.startswith("symphonia") and not fs: fs = [f"{raiz}/tools/licencias/MPL-2.0.txt"]
    if n == "anymap3": fs.append(f"{raiz}/tools/licencias/anymap3.txt")
    if n == "epaint_default_fonts": fs += sorted(glob.glob(d + "/fonts/*.txt"))
    # fuera los archivos de las licencias que no se han elegido (LICENSE-APACHE si se elige MIT)
    quiero = {ARCHIVO.get(i, i.upper()) for i in usa}
    def sobra(f):
        b = os.path.basename(f).upper()
        dice = {w for w in ARCHIVO.values() if re.search(rf"(?<![A-Z0-9]){w}(?![A-Z])", b)}
        return bool(dice) and not dice & quiero
    return [f for f in fs if not sobra(f)] or fs

entradas = []   # (nombre, versión, licencia declarada, elegida, de dónde)
bloques = {}    # texto normalizado → [texto, [quién lo usa]]

def pon(quien, texto):
    k = re.sub(r"\s+", " ", texto).strip()
    b = bloques.setdefault(k, [texto.strip("\n").rstrip(), []])
    if quien not in b[1]: b[1].append(quien)

meta = {(p["name"], p["version"]): p for p in json.load(open(metadata))["packages"]}
vistos, propios = set(), []
for l in open(arbol):
    n, v = l.split()[:2]
    if (n, v[1:]) in vistos: continue
    vistos.add((n, v[1:]))
mpl = []
for n, v in sorted(vistos, key=lambda x: (x[0].lower(), x[1])):
    p = meta[n, v]
    if n in ("vst3-sys", "vst3-com"): errores.append(f"{n} {v}: es el VST3 antiguo (GPLv3)")
    d = os.path.dirname(p["manifest_path"])
    if d.startswith(raiz + "/") and not d.startswith(raiz + "/vendor/"):
        propios.append(n); continue
    lic = p["license"]
    if not lic:
        errores.append(f"{n} {v}: no declara licencia"); continue
    usa = elige(lic)
    if nota(usa) == 2: errores.append(f"{n} {v}: {lic}: obliga a abrir el código o no está en la lista de conocidas")
    if "MPL-2.0" in usa:
        mpl.append((n, v))
        if not (p["source"] or "").startswith("registry+"): errores.append(f"{n} {v}: MPL-2.0 con cambios propios: habría que publicarlos")
    de = f"https://crates.io/crates/{n}/{v}" if (p["source"] or "").startswith("registry+") else (p["repository"] or p["homepage"] or "")
    if d.startswith(raiz + "/vendor/"):
        de = "https://github.com/BillyDM/egui-baseview" if n == "egui-baseview" else "https://github.com/robbert-vdh/nih-plug"
        de += " (con cambios)"
    entradas.append((n, v, lic, " AND ".join(sorted(usa)), de))
    fs = textos(p, usa)
    if not fs: errores.append(f"{n} {v}: falta el texto de la licencia ({lic})")
    for f in fs: pon(f"{n} {v}", lee(f))
if mpl: avisos.append("MPL-2.0 (hay que decir dónde está su código; no alcanza al del plugin): " + ", ".join(f"{n} {v}" for n, v in mpl))

# --- biblioteca estándar de Rust: el código propio y los crates de fuera que entran en macOS ---
doc = f"{sysroot}/share/doc/rust"
version = rustc.split()[1]
entradas.append(("Biblioteca estándar de Rust", version, "MIT OR Apache-2.0", "MIT", "https://github.com/rust-lang/rust"))
try:
    t = lee(f"{doc}/licenses/MIT.txt")
    pon(f"Biblioteca estándar de Rust {version}", "MIT License\n\nCopyright (c) The Rust Project Contributors\n\n" + t[t.index("Permission is"):])
    pon(f"Biblioteca estándar de Rust {version} (tablas de Unicode)", lee(f"{doc}/licenses/Unicode-3.0.txt"))
    h = lee(f"{doc}/COPYRIGHT-library.html")
    for trozo in re.split(r"<h3>\W*", h)[1:]:
        quien = trozo.split("</h3>")[0].strip()
        if re.sub(r"-\d.*", "", quien) not in ("cfg-if", "foldhash", "gimli", "hashbrown", "libc", "memchr", "rustc-demangle"): continue
        for titulo, t in re.findall(r"<summary><code>(.*?)</code></summary>\s*<pre>(.*?)</pre>", trozo, re.S):
            if "APACHE" not in titulo.upper(): pon(f"{quien} (biblioteca estándar de Rust)", html.unescape(t))
except OSError as e: errores.append(f"biblioteca estándar de Rust: {e}")

# --- C++: el envoltorio y los SDK ---
sdk = "target/sdk"
def fuera(n, v, lic, de, f, texto=None):
    entradas.append((n, v, lic, lic, de))
    try: pon(f"{n} {v}".strip(), texto or lee(f))
    except OSError: errores.append(f"{n}: falta {f}")
def busca(f, patron, *mas):
    try: t = lee(f)
    except OSError: errores.append(f"falta {f}"); return "?"
    return ".".join(m.group(1) if (m := re.search(q, t)) else "?" for q in (patron, *mas))
commit = busca("vst3/CMakeLists.txt", r"GIT_TAG ([0-9a-f]{7})")
fuera("clap-wrapper", commit, "MIT", "https://github.com/free-audio/clap-wrapper (con cambios)", f"{sdk}/clap-wrapper-src/LICENSE")
f = f"{sdk}/clap-wrapper-src/libs/fmt/fmt/format.h"
fuera("fmt (dentro de clap-wrapper)", "", "MIT", "https://github.com/fmtlib/fmt", f,
      (m.group(1) if os.path.exists(f) and (m := re.match(r"\s*/\*(.*?)\*/", lee(f), re.S)) else None))
entradas.append(("PreSonus Plug-In Extensions (dentro de clap-wrapper)", "", "dominio público", "dominio público",
                 "https://github.com/fenderdigital/presonus-plugin-extension"))
v = busca(f"{sdk}/clap/include/clap/version.h", *[rf"define CLAP_VERSION_{x} (\d+)" for x in ("MAJOR", "MINOR", "REVISION")])
fuera("CLAP", v, "MIT", "https://github.com/free-audio/clap", f"{sdk}/clap/LICENSE")
v = busca(f"{sdk}/vst3sdk/pluginterfaces/vst/vsttypes.h", r'define kVstVersionString\s+"VST ([\d.]+)"')
f = f"{sdk}/vst3sdk/LICENSE.txt"
fuera("SDK de VST 3", v, "MIT", "https://github.com/steinbergmedia/vst3sdk", f)
if os.path.exists(f) and not re.search(r"^MIT License", lee(f), re.M): errores.append("SDK de VST 3: esta versión no es MIT (hasta la 3.7 era GPLv3 o contrato)")
fuera("AudioUnitSDK (Apple)", busca("tools/build_au.sh", r"AudioUnitSDK ([\d.]+\d)"), "Apache-2.0", "https://github.com/apple/AudioUnitSDK", f"{sdk}/AudioUnitSDK/LICENSE.txt")

# --- letras del plugin (las de egui van con epaint_default_fonts) ---
familias = {}
for f in sorted(glob.glob("plugin/assets/**/*.[to]tf", recursive=True)): familias.setdefault(f.rsplit("-", 1)[0], []).append(f)
for base, fs in familias.items():
    n = os.path.basename(base)
    ts = [t for t in glob.glob(base + "-*") if re.search(r"licen[sc]e|ofl", t, re.I)]
    if not ts: errores.append(f"letra {n}: falta su licencia ({base}-LICENSE.txt)"); continue
    t = lee(ts[0])
    lic = "OFL-1.1" if "SIL OPEN FONT LICENSE" in t.upper() else "MIT AND Bitstream-Vera" if "Bitstream Vera License" in t else None
    if not lic: errores.append(f"letra {n}: licencia desconocida ({ts[0]})"); continue
    url = re.search(r"https?://github[^\s)]+", t)
    entradas.append((f"Letra {n}", "", lic, lic, url.group(0) if url else "https://github.com/source-foundry/Hack" if n == "Hack" else ""))
    pon(f"Letra {n}", t)

for a in avisos: print("aviso:", a, file=sys.stderr)
for e in errores: print("ERROR:", e, file=sys.stderr)
if errores: sys.exit(1)

# --- el archivo ---
version = next(p["version"] for p in meta.values() if p["name"] == propios[0])
raya = "=" * 100
L = [f"{nombre} {version} para macOS: licencias de terceros", "",
     f"{nombre} incluye el software y las letras de esta lista, cada uno con su licencia. Los textos van debajo.",
     "Este archivo no trata de la licencia del propio plugin.", ""]
if mpl:
    L += ["CÓDIGO CON MPL-2.0", "",
          "Estos componentes se usan sin cambios. Su código fuente está, con la Mozilla Public License 2.0, en:"]
    L += [f"  {n} {v}: https://crates.io/api/v1/crates/{n}/{v}/download" for n, v in mpl]
    L += ["y en https://github.com/pdeljanov/Symphonia", ""] if all(n.startswith("symphonia") for n, _ in mpl) else [""]
L += [raya, "COMPONENTES", raya, ""]
for n, v, lic, usa, de in entradas:
    L.append(f"{n} {v}".rstrip() + f"\n    {lic}" + (f" (se usa con {usa})" if usa.replace(" ", "") != lic.replace(" ", "") else "") + (f"\n    {de}" if de else ""))
L += ["", raya, "TEXTOS", raya]
for t, quien in bloques.values():
    L += ["", "-" * 100, "Se aplica a: " + ", ".join(quien), "-" * 100, "", t]
os.makedirs(os.path.dirname(salida) or ".", exist_ok=True)
open(salida, "w", encoding="utf-8").write("\n".join(L) + "\n")
print(f"{salida}: {len(entradas)} componentes, {len(bloques)} textos")
PY
