#!/usr/bin/env python3
"""El estilo «Eggers» de CedarLabs como PowerGrade de DaVinci Resolve (T070, DT095).

    python3 scripts/powergrade.py CARPETA     escribe EGGERS.drx y EGGERS F-LOG.drx
    python3 scripts/powergrade.py --probar    los escribe en memoria, los vuelve a leer y comprueba lo que llevan

Cinco nodos, cada uno con su nombre, para apagarlo o moverlo: entrada en log, exposición, filtro ortocromático, curva y grano.
Un .drx es el XML de una imagen de la galería; los nodos van en `Body`: un byte 0x81 y un mensaje de Protocol Buffers comprimido
con zstd. No hay documentación: el formato se aprendió leyendo un fichero de Resolve, y Resolve Studio 19 acepta éstos.

Los números de la curva NO son los del preset: son los puntos con los que Resolve, que interpola a su manera, dibuja la curva del
preset (1,04 niveles de 255 de diferencia como mucho). Si cambia `cl.eggers`, hay que volver a medirlos dentro de Resolve.
"""
import datetime
import re
import struct
import sys
import uuid
from pathlib import Path

try:
    from compression import zstd                      # Python 3.14
except ImportError:                                   # pragma: no cover
    sys.exit("powergrade: hace falta Python 3.14 o posterior (compression.zstd)")

MEZCLA = (0.072, 0.543, 0.385)                        # cuánto pesan el rojo, el verde y el azul
CURVA_X = (0.0, 244.0, 300.0, 344.0, 756.0, 1023.0)
CURVA_Y = (0.0, 91.025, 149.752, 200.207, 691.091, 931.058)
CURVA_PENDIENTE = (0.523, 1.358, 1.233, 1.5, 1.183, 0.951)
GRANO = dict(CompositeType="COMPOSITE_OVERLAY", GrainSize=0.48, GrainStrength=0.30, IsGrainOnly=False, Opacity=1.0, Textureness=0.26,
             blendIn=1.0, filmGrainPresets="GRAIN_PRE_CUSTOM", resolvefxVersion="3.2", saturation=0.0, softness=0.235)
F_LOG = ("REC2020_COLORSPACE", "FLOG_OETF_GAMMA")
NODOS = ("ENTRADA LOG", "EXPOSICION", "FILTRO ORTO", "CURVA", "GRANO")

VENTANAS = ((2, 2284847153), (3, 2289041438), (4, 2286944272), (5, 2293235730), (6, 2295332884), (18, 2297430029))
P_MEZCLA, P_CURVAS = 0x860000A7, (0x86000506, 0x86000507, 0x86000508, 0x86000509)
# sin estos seis, Resolve no usa la mezcla tal cual: la cambia por la luminancia de Rec.709 (medido)
TAL_CUAL = ((0x860000B3, 2), (0x860000B4, 2), (0x860000B7, 1), (0x860000B8, 1), (0x860000BC, 0), (0x860000CF, 2))
FX, FX_CONTEXTO, FX_3, FX_VALORES, ACTIVO = 3221225545, 3221225566, 3221225571, 3221225607, 3221225473


def _var(n):
    n &= (1 << 64) - 1
    o = bytearray()
    while n > 127:
        o.append(n & 127 | 128)
        n >>= 7
    return bytes(o) + bytes([n])


def ent(campo, v): return _var(campo << 3) + _var(v)
def flo(campo, v): return _var(campo << 3 | 5) + struct.pack("<f", v)
def dob(campo, v): return _var(campo << 3 | 1) + struct.pack("<d", v)


def men(campo, v):
    v = v.encode() if isinstance(v, str) else v
    return _var(campo << 3 | 2) + _var(len(v)) + v


TAMANO = men(3, ent(1, 1920) + ent(2, 1080) + flo(3, 1) + ent(4, 1920) + ent(5, 1080) + flo(6, 1) + ent(7, 1920) + ent(8, 1080) + ent(9, 4294967295))


def _corrector(tipo, parametros):
    return men(1, ent(1, tipo) + ent(3, 1) + men(6, men(2, ent(1, 1) + b"".join(men(3, ent(1, i) + men(2, v)) for i, v in parametros))))


def efecto(nombre, nodo, valores):
    """Un efecto de Resolve (ResolveFX) con sus valores."""
    def valor(v):
        return ent(3, int(v)) if isinstance(v, bool) else men(5, v) if isinstance(v, str) else dob(2, v)
    fx = "com.blackmagicdesign.resolvefx." + nombre
    cuerpo = ent(1, 5195353) + men(2, fx) + men(3, "OfxImageEffectContextFilter") + ent(4, 1) + b"".join(men(5, men(1, k) + men(2, valor(v))) for k, v in valores)
    return [(FX, men(2, men(5, fx))), (FX_CONTEXTO, men(2, men(5, f"OfxImageEffectContextFilter_{uuid.uuid4()}_{nodo}"))), (FX_3, ent(4, 0)), (FX_VALORES, men(21, cuerpo))]


def nodo(i, nombre, parametros=(), fx=(), activo=True, color=None):
    c = _corrector(1, parametros) if parametros else b""
    c += b"".join(_corrector(t, [(p, men(10, flo(1, 1) + flo(5, 1) + flo(9, 1)))]) for t, p in VENTANAS) + men(2, bytes([3, 4, 5, 6, 18]))
    g = men(1, ent(1, ACTIVO) + men(2, ent(2, 2 if activo else 0)))
    g += b"".join(men(1, ent(1, k) + (v if k in (FX, FX_CONTEXTO) else men(2, v))) for k, v in fx)
    return men(7, ent(1, i) + ent(2, i) + ent(4, 120 + 200 * (i - 1)) + ent(5, 220) + men(6, nombre) + ent(7, 1) + ent(8, 44) + men(9, c) + men(10, g)
               + ent(12, 42639794583) + (men(15, color) if color else b""))


def _cierre(q):
    return men(3, ent(4, 190) + ent(5, 180) + ent(7, 1) + ent(8, q) + men(9, b"") + men(10, men(1, ent(1, ACTIVO) + men(2, ent(2, 2)))) + ent(12, 42639794583))


def grafo(nodos):
    """Los nodos en fila: la entrada al primero, cada uno al siguiente y el último a la salida."""
    k = len(nodos)
    enlaces = b"".join(men(8, ent(1, j) + ent(3, j + 1) + ent(5, 64) + ent(6, 64) + ent(7, 100 + j)) for j in range(1, k))
    entrada = men(9, ent(1, 2) + ent(2, 80) + men(3, ent(1, 90) + ent(2, 64) + ent(3, 2) + ent(4, 1)))
    salida = men(10, ent(1, 3) + ent(2, 64) + men(3, ent(1, 91) + ent(2, 64) + ent(3, 3) + ent(4, k)))
    return men(1, ent(1, k) + ent(2, 1) + TAMANO + b"".join(nodos) + enlaces + entrada + salida + ent(11, 1) + ent(12, 85279589166)) + _cierre(84)


PISTA = men(1, ent(1, 4294967295) + ent(2, 1) + TAMANO + ent(4, 282598) + men(9, ent(1, 2) + ent(2, 64)) + men(10, ent(1, 3) + ent(2, 64)) + ent(11, 1) + ent(12, 85279589166)) + _cierre(85)


def mezcla(pesos):
    return [(0x6000005, flo(1, 1))] + [(P_MEZCLA + k, flo(1, v)) for k, v in enumerate(tuple(pesos) * 3)] + [(k, ent(2, v)) for k, v in TAL_CUAL]


def curva(xs, ys, ms):
    """La misma curva para los tres canales y la luminancia: cada punto con sus dos tiradores, a un tercio del tramo."""
    p = [(-1024, -1024)]
    for i, (x, y, m) in enumerate(zip(xs, ys, ms)):
        if i:
            h = (x - xs[i - 1]) / 3
            p.append((x - h, y - h * m))
        p.append((x, y))
        if i < len(xs) - 1:
            h = (xs[i + 1] - x) / 3
            p.append((x + h, y + h * m))
    v = men(8, b"".join(men(1, (flo(1, a) if a else b"") + (flo(2, b) if b else b"")) for a, b in p))
    return [(0x860000BB + k, ent(2, 0)) for k in (0, 2, 3, 4)] + [(k, v) for k in P_CURVAS]


def eggers(en_log):
    cst = [("inputColorSpace", F_LOG[0]), ("inputGamma", F_LOG[1]), ("outputColorSpace", "REC709_COLORSPACE"), ("outputGamma", "REC709_GAMMA"), ("resolvefxVersion", "2.0")]
    return [nodo(1, NODOS[0], fx=efecto("colorspacetransform", 1, cst), activo=en_log, color="ClipColorOrange"),
            nodo(2, NODOS[1]),
            nodo(3, NODOS[2], mezcla(MEZCLA)),
            nodo(4, NODOS[3], curva(CURVA_X, CURVA_Y, CURVA_PENDIENTE)),
            nodo(5, NODOS[4], fx=efecto("filmgrain", 5, GRANO.items()), color="ClipColorTeal")]


def _version(cuerpo, tipo, hay):
    return f"""  <ListMgt::LmVersion DbId="{uuid.uuid4()}">
   <FieldsBlob/>
   <Name/>
   <HasCorrection>{hay}</HasCorrection>
   <VerType>{tipo}</VerType>
   <ImplVersion>1</ImplVersion>
   <IncludedInRecording>true</IncludedInRecording>
   <FlatPassEnabled>false</FlatPassEnabled>
   <RGBAOutputEnabled>false</RGBAOutputEnabled>
   <Body>{(bytes([0x81]) + zstd.compress(cuerpo)).hex()}</Body>
   <UseVersionClipProcParams>true</UseVersionClipProcParams>
  </ListMgt::LmVersion>
"""


def drx(nodos, etiqueta):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!--DbAppVer="19.0.0.0069" DbPrjVer="14"-->
<Gallery::GyStill DbId="{uuid.uuid4()}">
 <FieldsBlob/>
 <SrcHint>{etiqueta}</SrcHint>
 <SrcType>1</SrcType>
 <GalleryPath/>
 <Label>{etiqueta}</Label>
 <RecTC>01:00:00:00</RecTC>
 <SrcTC>00:00:00:00</SrcTC>
 <DpxDescriptor>50</DpxDescriptor>
 <Width>1920</Width>
 <Height>1080</Height>
 <BitDepth>10</BitDepth>
 <PAR>1</PAR>
 <Endianship>1</Endianship>
 <CreateTime>{datetime.datetime.now().isoformat(timespec="milliseconds")}</CreateTime>
 <pClipFullVer>
{_version(grafo(nodos), 0, "true")} </pClipFullVer>
 <pTrackVer>
{_version(PISTA, 1, "false")} </pTrackVer>
 <PrimaryCCMode>0</PrimaryCCMode>
 <ClipThumbnails/>
 <TrackThumbnails/>
 <ReelName/>
</Gallery::GyStill>
""".replace("\n", "\r\n")


def leer(texto):
    """Lo que lleva un .drx, leído sin usar nada de lo de arriba: [(nombre, activo, {parámetro: valor en bruto}, bytes del nodo)], enlaces."""
    def campos(d):
        i, o = 0, []

        def var():
            nonlocal i
            n = s = 0
            while True:
                c = d[i]
                i += 1
                n |= (c & 127) << s
                s += 7
                if c < 128:
                    return n
        while i < len(d):
            k = var()
            largo = {0: None, 1: 8, 5: 4}.get(k & 7, -1)
            if largo is None:
                o.append((k >> 3, var()))
                continue
            largo = var() if largo == -1 else largo
            o.append((k >> 3, d[i:i + largo]))
            i += largo
        return o

    def uno(d, *ruta):
        for c in ruta:
            d = next(v for k, v in campos(d) if k == c)
        return d
    datos = bytes.fromhex(re.search(r"<Body>([0-9a-f]+)</Body>", texto)[1])
    raiz = uno(zstd.decompress(datos[1:]), 1)
    nodos, enlaces = [], []
    for k, v in campos(raiz):
        if k == 7:
            f, valores = dict(campos(v)), {}
            for q, c in campos(f[9]):
                if q == 1 and uno(c, 1) == 1:
                    valores = {uno(p, 1): uno(p, 2) for z, p in campos(uno(c, 6, 2)) if z == 3}
            nodos.append((f[6].decode(), uno(f[10], 1, 2, 2) == 2, valores, v))
        elif k == 8:
            f = dict(campos(v))
            enlaces.append((f[1], f[3]))
    return nodos, enlaces


def probar():
    for en_log in (False, True):
        nodos, enlaces = leer(drx(eggers(en_log), "PRUEBA"))
        assert tuple(n[0] for n in nodos) == NODOS, [n[0] for n in nodos]
        assert [n[1] for n in nodos] == [en_log, True, True, True, True], "encendidos"
        assert enlaces == [(1, 2), (2, 3), (3, 4), (4, 5)], enlaces
        m = nodos[2][2]
        pesos = [struct.unpack("<f", m[0x860000A7 + k][1:])[0] for k in range(9)]
        assert all(abs(a - b) < 1e-6 for a, b in zip(pesos, [0.072, 0.543, 0.385] * 3)), pesos
        assert all(m[k] == bytes([16, v]) for k, v in {0x860000B3: 2, 0x860000B4: 2, 0x860000B7: 1, 0x860000B8: 1, 0x860000BC: 0, 0x860000CF: 2}.items()), "mezcla tal cual"
        c = nodos[3][2]
        assert len({c[k] for k in P_CURVAS}) == 1, "las cuatro curvas, la misma"
        assert c[P_CURVAS[0]].count(struct.pack("<f", 1023.0)) == 1 and struct.pack("<f", 931.058) in c[P_CURVAS[0]], "último punto"
        assert b"FLOG_OETF_GAMMA" in nodos[0][3] and b"resolvefx.filmgrain" in nodos[4][3], "efectos"
    print("powergrade: 2 ficheros, 5 nodos cada uno, bien")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    if sys.argv[1] == "--probar":
        probar()
    else:
        destino = Path(sys.argv[1])
        for etiqueta, en_log in (("EGGERS", False), ("EGGERS F-LOG", True)):
            f = destino / f"{etiqueta}.drx"
            if f.exists():
                sys.exit(f"powergrade: ya existe {f}; no lo piso")
            f.write_text(drx(eggers(en_log), etiqueta), encoding="utf-8", newline="")
            print(f)
