#!/usr/bin/env python3
"""Las licencias de lo que enlaza la app (las dependencias normales de `cedar-bridge`), contadas desde `cargo metadata`.

Sale 1 si alguna no está en PERMITIDAS: una licencia nueva se mira y, si vale, se añade aquí y a THIRD_PARTY.md.
Uso: python3 scripts/licencias.py                  (desde la raíz del repo; necesita cargo en el PATH)
     python3 scripts/licencias.py --textos SALIDA   además, junta en SALIDA el texto de cada licencia y cada aviso: quien
                                                    recibe la app los recibe con ella (lo piden la MIT, la BSD y la Apache)
"""
import collections
import json
import pathlib
import re
import subprocess
import sys

RAIZ = pathlib.Path(__file__).resolve().parent.parent
PERMITIDAS = {
    "MIT OR Apache-2.0", "MIT/Apache-2.0", "Apache-2.0 OR MIT", "MIT", "BSD-3-Clause", "BSD-3-Clause/MIT",
    "BSD-3-Clause OR Apache-2.0", "MIT OR Apache-2.0 OR Zlib", "Unlicense OR MIT", "MIT OR Zlib OR Apache-2.0",
    "Zlib OR Apache-2.0 OR MIT", "0BSD OR MIT OR Apache-2.0", "BSD-2-Clause OR Apache-2.0 OR MIT", "Zlib",
    "(MIT OR Apache-2.0) AND IJG", "(Apache-2.0 OR MIT) AND BSD-3-Clause", "(MIT OR Apache-2.0) AND Unicode-3.0",
    # I13.6 (DT051), lo que trae wgpu: Apache-2.0 sola (codespan-reporting, spirv), ISC (libloading), y otra grafía de MIT o
    # Apache-2.0 (rustc-hash). Permisivas; ninguna de las dos Apache-2.0 trae `NOTICE` (mirado el 20-dic).
    "Apache-2.0", "ISC", "Apache-2.0/MIT",
}


DRIVER = RAIZ / "app/.build/checkouts/CedarScan"
AVISOS = re.compile(r"(?i)^(licen[cs]e|copying|notice|unlicense|copyright)")


def enlazados(carpeta: pathlib.Path, de: str) -> list[dict]:
    """Los paquetes que enlaza `de` (dependencias normales, y las suyas), con él."""
    salida = subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=carpeta, capture_output=True, text=True,
                            check=True).stdout
    m = json.loads(salida)
    paquetes = {p["id"]: p for p in m["packages"]}
    nodos = {n["id"]: n for n in m["resolve"]["nodes"]}
    raiz = next(p["id"] for p in m["packages"] if p["name"] == de)
    vistos, pila = set(), [raiz]
    while pila:
        i = pila.pop()
        if i in vistos:
            continue
        vistos.add(i)
        pila += [d["pkg"] for d in nodos[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [paquetes[i] for i in vistos]


def avisos_de(p: dict) -> list[pathlib.Path]:
    """Los ficheros de licencia y aviso de un paquete: junto a su Cargo.toml o, si es uno de varios de un repo, en la raíz."""
    d = pathlib.Path(p["manifest_path"]).parent
    for c in (d, *d.parents):
        f = sorted(x for x in c.iterdir() if x.is_file() and AVISOS.match(x.name))
        if f or (c / ".git").exists() or c.parent.name in ("src", "checkouts"):
            return f
    return []


def textos(salida: pathlib.Path) -> int:
    """Un fichero con cada texto una sola vez y, delante, de quién es."""
    if not (DRIVER / "driver").is_dir():
        print(f"licencias: falta {DRIVER} (swift build lo baja)", file=sys.stderr)
        return 1
    grupos: dict[str, list[str]] = {}
    sin = []
    for p in enlazados(RAIZ / "engine", "cedar-bridge") + enlazados(DRIVER / "driver", "cedar-v100"):
        if p["name"] in ("cedar-bridge", "cedar-engine", "cedar-develop", "cedar-library"):
            continue
        quien = f"{p['name']} {p['version']} ({p['license']}) {p['repository'] or ''}".strip()
        ficheros = avisos_de(p)
        if not ficheros:
            sin.append(quien)
        for f in ficheros:
            quienes = grupos.setdefault(f.read_text(encoding="utf-8", errors="replace").strip(), [])
            if quien not in quienes:
                quienes.append(quien)
    raya = "\n" + "=" * 100 + "\n"
    trozos = [(RAIZ / "LICENSE").read_text(), (RAIZ / "NOTICE.md").read_text(), (RAIZ / "THIRD_PARTY.md").read_text()]
    trozos += ["\n".join(sorted(q)) + "\n\n" + t for t, q in sorted(grupos.items(), key=lambda x: sorted(x[1])[0])]
    if sin:
        trozos.append("Sin fichero de licencia en su paquete; vale la que declaran:\n" + "\n".join(sorted(set(sin))))
    salida.write_text(raya.join(trozos) + "\n", encoding="utf-8")
    print(f"licencias: {len(grupos)} textos en {salida}; {len(set(sin))} paquetes sin fichero")
    return 0


def main() -> int:
    ajenos = [p for p in enlazados(RAIZ / "engine", "cedar-bridge") if not p["name"].startswith("cedar-")]
    cuenta = collections.Counter(p["license"] or "(sin campo license)" for p in ajenos)
    print(f"{len(ajenos)} crates de terceros enlazados")
    for lic, n in cuenta.most_common():
        print(f"  {n:4d}  {lic}")
    for p in sorted(ajenos, key=lambda p: p["name"]):
        if p["source"] and p["source"].startswith("git"):
            print(f"  git: {p['name']} {p['version']} ({p['license']}) {p['source'].split('#')[0]}")
    fuera = sorted(lic for lic in cuenta if lic not in PERMITIDAS)
    if fuera:
        print("FUERA DE LA LISTA:", "; ".join(f"{lic} ({', '.join(p['name'] for p in ajenos if p['license'] == lic)})" for lic in fuera))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(textos(pathlib.Path(sys.argv[2])) if sys.argv[1:2] == ["--textos"] and len(sys.argv) == 3 else main())
