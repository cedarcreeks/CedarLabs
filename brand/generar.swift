// La marca de CedarLabs desde una sola geometría (DT012, spec §4): SVG, PDF, PNG e .icns.
// Uso: swift brand/generar.swift brand   (escribe en brand/svg, brand/pdf, brand/png y brand/CedarLabs.icns)
//      swift brand/generar.swift brand --cedarscan DIR   (sólo la marca de CedarScan, el escáner del V100, en DIR)
//      swift brand/generar.swift brand --fujilink DIR    (el icono de Fujilink, en DIR)
import CoreGraphics
import CoreText
import Foundation
import ImageIO
import UniformTypeIdentifiers

// ── Paleta (§4.4) ────────────────────────────────────────────────────────────────────────────────────────────────────
struct Color { let hex: String; var cg: CGColor {
    let v = Int(hex.dropFirst(), radix: 16)!
    return CGColor(srgbRed: CGFloat((v >> 16) & 255) / 255, green: CGFloat((v >> 8) & 255) / 255,
                   blue: CGFloat(v & 255) / 255, alpha: 1) } }
let cedar = Color(hex: "#92552F"), ivory = Color(hex: "#F5EBDD"), charcoal = Color(hex: "#222222")

// ── Geometría: lienzo de 1024 × 1024, y hacia abajo ──────────────────────────────────────────────────────────────────
enum Seg { case m(Double, Double), l(Double, Double), c(Double, Double, Double, Double, Double, Double), z }
typealias Trazo = [Seg]

/// El pez se dibuja en sus propias coordenadas y se monta sobre la placa con una escala y un centro.
let escalaPez = 0.9, centroPez = (x: 543.0, y: 414.0), montaje = (x: 512.0, y: 492.0)
func px(_ x: Double) -> Double { montaje.x + (x - centroPez.x) * escalaPez }
func py(_ y: Double) -> Double { montaje.y + (y - centroPez.y) * escalaPez }
func t(_ s: Trazo) -> Trazo { s.map {
    switch $0 {
    case let .m(x, y): return .m(px(x), py(y))
    case let .l(x, y): return .l(px(x), py(y))
    case let .c(a, b, c, d, x, y): return .c(px(a), py(b), px(c), py(d), px(x), py(y))
    case .z: return .z
    } } }

/// El pez, de perfil y mirando a la izquierda: cuerpo, cola en horquilla y aleta dorsal.
let cuerpo = t([.m(178, 452), .c(232, 372, 420, 318, 562, 322), .c(664, 326, 742, 382, 792, 428), .l(792, 478),
                .c(742, 522, 664, 574, 562, 578), .c(420, 582, 232, 532, 178, 452), .z])
let cola = t([.m(770, 444), .l(908, 330), .c(884, 398, 878, 424, 862, 453), .c(878, 482, 884, 508, 908, 576),
              .l(770, 464), .z])
let dorsal = t([.m(424, 340), .c(468, 300, 522, 262, 596, 246), .c(604, 288, 618, 318, 654, 340), .z])
let pez = [cuerpo, cola, dorsal]
/// La agalla: un arco que se recorta del pez.
let agalla = t([.m(338, 370), .c(372, 420, 372, 486, 338, 536)])
let ojo = (x: px(262), y: py(432))
/// La placa, detrás del pez: un tablero horizontal con los extremos biselados, más alto que el cuerpo para que se vea
/// arriba y abajo (si no, el pez parece sobre una tabla de cortar, no colgado).
let placa: Trazo = [.m(162, 364), .l(862, 364), .l(942, 444), .l(942, 604), .l(862, 684), .l(162, 684), .l(82, 604),
                    .l(82, 444), .z]

struct Variante { let hueco: Double; let ojoR: Double; let agalla: Bool }
let normal = Variante(hueco: 18, ojoR: 15, agalla: true)
/// Para 32 px o menos: hueco y ojo mayores, sin agalla (a ese tamaño sería medio píxel).
let reducida = Variante(hueco: 40, ojoR: 30, agalla: false)

// ── SVG ──────────────────────────────────────────────────────────────────────────────────────────────────────────────
func d(_ s: Trazo) -> String { s.map {
    switch $0 {
    case let .m(x, y): return "M\(f(x)) \(f(y))"
    case let .l(x, y): return "L\(f(x)) \(f(y))"
    case let .c(a, b, c, d, x, y): return "C\(f(a)) \(f(b)) \(f(c)) \(f(d)) \(f(x)) \(f(y))"
    case .z: return "Z"
    } }.joined(separator: " ") }
func f(_ v: Double) -> String { v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v) }

/// El símbolo en SVG con huecos de verdad (máscaras): funciona sobre cualquier fondo.
func simboloSVG(pez cp: Color, placa cpl: Color, _ v: Variante, id: String) -> String {
    let pezD = pez.map { "<path d=\"\(d($0))\"/>" }.joined()
    let agallaSVG = v.agalla ? "<path d=\"\(d(agalla))\" fill=\"none\" stroke=\"#000\" stroke-width=\"13\" stroke-linecap=\"round\"/>" : ""
    return """
    <defs>
      <mask id="\(id)-placa" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024">
        <rect width="1024" height="1024" fill="#fff"/>
        <g fill="#000" stroke="#000" stroke-width="\(f(v.hueco * 2))" stroke-linejoin="round">\(pezD)</g>
      </mask>
      <mask id="\(id)-pez" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024">
        <rect width="1024" height="1024" fill="#fff"/>
        <circle cx="\(f(ojo.x))" cy="\(f(ojo.y))" r="\(f(v.ojoR))" fill="#000"/>\(agallaSVG)
      </mask>
    </defs>
    <path d="\(d(placa))" fill="\(cpl.hex)" mask="url(#\(id)-placa)"/>
    <g fill="\(cp.hex)" mask="url(#\(id)-pez)">\(pezD)</g>
    """
}

func svg(_ cuerpo: String, ancho: Int = 1024, alto: Int = 1024, fondo: Color? = nil, titulo: String) -> String {
    let bg = fondo.map { "<rect width=\"\(ancho)\" height=\"\(alto)\" fill=\"\($0.hex)\"/>\n" } ?? ""
    return """
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 \(ancho) \(alto)" width="\(ancho)" height="\(alto)" role="img" aria-label="\(titulo)">
    <title>\(titulo)</title>
    \(bg)\(cuerpo)
    </svg>

    """
}

// ── CoreGraphics (PNG, PDF) ──────────────────────────────────────────────────────────────────────────────────────────
func cgPath(_ s: Trazo) -> CGPath {
    let p = CGMutablePath()
    for seg in s {
        switch seg {
        case let .m(x, y): p.move(to: CGPoint(x: x, y: y))
        case let .l(x, y): p.addLine(to: CGPoint(x: x, y: y))
        case let .c(a, b, c, d, x, y): p.addCurve(to: CGPoint(x: x, y: y), control1: CGPoint(x: a, y: b), control2: CGPoint(x: c, y: d))
        case .z: p.closeSubpath()
        }
    }
    return p
}

/// Dibuja el símbolo en coordenadas del lienzo de 1024 (el contexto ya transformado). Los huecos se recortan con
/// capas de transparencia, así que el fondo que haya debajo se ve a través de ellos.
func dibujarSimbolo(_ ctx: CGContext, pez cp: Color, placa cpl: Color, _ v: Variante) {
    // Placa con el hueco del pez.
    ctx.beginTransparencyLayer(auxiliaryInfo: nil)
    ctx.setFillColor(cpl.cg); ctx.addPath(cgPath(placa)); ctx.fillPath()
    ctx.setBlendMode(.clear)
    for s in pez { ctx.addPath(cgPath(s)) }
    ctx.setLineWidth(v.hueco * 2); ctx.setLineJoin(.round); ctx.drawPath(using: .fillStroke)
    ctx.endTransparencyLayer()
    // Pez con el ojo y la agalla.
    ctx.setBlendMode(.normal)
    ctx.beginTransparencyLayer(auxiliaryInfo: nil)
    ctx.setFillColor(cp.cg); for s in pez { ctx.addPath(cgPath(s)) }; ctx.fillPath()
    ctx.setBlendMode(.clear)
    ctx.addEllipse(in: CGRect(x: ojo.x - v.ojoR, y: ojo.y - v.ojoR, width: v.ojoR * 2, height: v.ojoR * 2)); ctx.fillPath()
    if v.agalla { ctx.addPath(cgPath(agalla)); ctx.setLineWidth(13); ctx.setLineCap(.round); ctx.strokePath() }
    ctx.endTransparencyLayer()
    ctx.setBlendMode(.normal)
}

/// El símbolo de CedarScan (el escáner del V100): la misma placa, y el pez «a medio escanear», macizo hasta la línea de
/// luz y en franjas horizontales después. Con `rayas: false` (iconos de 64 px o menos, donde las franjas serían ruido),
/// el pez entero macizo y sólo la línea.
func dibujarSimboloEscaneo(_ ctx: CGContext, pez cp: Color, placa cpl: Color, luz: Color, _ v: Variante, rayas: Bool) {
    let hazX = 566.0, franja = 13.0, paso = 25.0
    // Placa con el hueco del pez, como en el símbolo.
    ctx.beginTransparencyLayer(auxiliaryInfo: nil)
    ctx.setFillColor(cpl.cg); ctx.addPath(cgPath(placa)); ctx.fillPath()
    ctx.setBlendMode(.clear)
    for s in pez { ctx.addPath(cgPath(s)) }
    ctx.setLineWidth(v.hueco * 2); ctx.setLineJoin(.round); ctx.drawPath(using: .fillStroke)
    ctx.endTransparencyLayer()
    ctx.setBlendMode(.normal)
    // El pez: macizo a la izquierda de la luz, en franjas a la derecha.
    ctx.beginTransparencyLayer(auxiliaryInfo: nil)
    ctx.saveGState()
    for s in pez { ctx.addPath(cgPath(s)) }
    ctx.clip()
    ctx.setFillColor(cp.cg)
    if rayas {
        ctx.fill(CGRect(x: 0, y: 0, width: hazX, height: 1024))
        var y = ojo.y - franja / 2 - paso * 12
        while y < 1024 { ctx.fill(CGRect(x: hazX, y: y, width: 1024 - hazX, height: franja)); y += paso }
    } else {
        ctx.fill(CGRect(x: 0, y: 0, width: 1024, height: 1024))
    }
    ctx.restoreGState()
    ctx.setBlendMode(.clear)
    ctx.addEllipse(in: CGRect(x: ojo.x - v.ojoR, y: ojo.y - v.ojoR, width: v.ojoR * 2, height: v.ojoR * 2)); ctx.fillPath()
    if v.agalla { ctx.addPath(cgPath(agalla)); ctx.setLineWidth(13); ctx.setLineCap(.round); ctx.strokePath() }
    ctx.endTransparencyLayer()
    ctx.setBlendMode(.normal)
    // La línea de luz, con su halo, un poco más alta que la placa.
    let (arriba, abajo) = (318.0, 730.0)
    ctx.setFillColor(luz.cg.copy(alpha: 0.22)!)
    ctx.fill(CGRect(x: hazX - (rayas ? 22 : 30), y: arriba, width: rayas ? 44 : 60, height: abajo - arriba))
    ctx.setFillColor(luz.cg)
    ctx.fill(CGRect(x: hazX - (rayas ? 5 : 11), y: arriba, width: rayas ? 10 : 22, height: abajo - arriba))
}

/// El símbolo de Fujilink (las fotos de la cámara al Mac, por wifi): el pez y su placa, más abajo, y tres arcos de señal
/// que salen de la aleta. Con `v` reducida (64 px o menos), dos arcos más gruesos.
func dibujarSimboloSenal(_ ctx: CGContext, pez cp: Color, placa cpl: Color, _ v: Variante) {
    let baja = 96.0, foco = CGPoint(x: 556, y: 330 + baja)
    ctx.saveGState(); ctx.translateBy(x: 0, y: baja); dibujarSimbolo(ctx, pez: cp, placa: cpl, v); ctx.restoreGState()
    ctx.setStrokeColor(cp.cg); ctx.setLineCap(.round); ctx.setLineWidth(v.agalla ? 26 : 44)
    for r in v.agalla ? [130.0, 192, 254] : [150.0, 250] {
        ctx.addArc(center: foco, radius: r, startAngle: -.pi * 0.72, endAngle: -.pi * 0.28, clockwise: false); ctx.strokePath()
    }
}

/// Contexto de mapa de bits sRGB con y hacia abajo y la escala del lienzo de 1024 al tamaño pedido.
func bitmap(_ ancho: Int, _ alto: Int, lienzo: Double = 1024) -> CGContext {
    let ctx = CGContext(data: nil, width: ancho, height: alto, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.translateBy(x: 0, y: CGFloat(alto)); ctx.scaleBy(x: 1, y: -1)
    ctx.scaleBy(x: CGFloat(Double(alto) / lienzo), y: CGFloat(Double(alto) / lienzo))
    ctx.interpolationQuality = .high
    ctx.setShouldAntialias(true)
    return ctx
}

func guardarPNG(_ ctx: CGContext, _ url: URL) {
    let d = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(d, ctx.makeImage()!, nil)
    precondition(CGImageDestinationFinalize(d))
}

/// El icono de macOS: cuadrado redondeado de 824 en un lienzo de 1024 (la rejilla de iconos de macOS), fondo marfil
/// plano y el símbolo dentro. Por debajo de 64 px, la variante reducida. Cada programa, su fondo y su símbolo (21-dic: un
/// icono propio para cada uno, no el mismo): CedarScan, carbón y el pez a medio escanear; Fujilink, cedro y la señal.
func dibujarIcono(_ ctx: CGContext, _ v: Variante, escala: CGFloat, _ marca: Marca) {
    let caja = CGRect(x: 100, y: 100, width: 824, height: 824)
    ctx.addPath(CGPath(roundedRect: caja, cornerWidth: 185, cornerHeight: 185, transform: nil))
    ctx.setFillColor((marca == .cedarscan ? charcoal : marca == .fujilink ? cedar : ivory).cg); ctx.fillPath()
    ctx.saveGState()
    ctx.translateBy(x: 512, y: 512); ctx.scaleBy(x: escala, y: escala); ctx.translateBy(x: -512, y: -512)
    switch marca {
    case .cedarlabs: dibujarSimbolo(ctx, pez: charcoal, placa: cedar, v)
    case .cedarscan: dibujarSimboloEscaneo(ctx, pez: ivory, placa: cedar, luz: ivory, v, rayas: v.agalla)
    case .fujilink: dibujarSimboloSenal(ctx, pez: ivory, placa: charcoal, v)
    }
    ctx.restoreGState()
}

enum Marca { case cedarlabs, cedarscan, fujilink }

/// El iconset de macOS en `destino` (.icns, con iconutil), y los PNG de 1024 y 64 si se pide `pngs`.
func icono(_ destino: URL, _ marca: Marca, pngs: URL? = nil) {
    let iconset = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("icono-\(getpid()).iconset")
    try? FileManager.default.removeItem(at: iconset)
    try! FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)
    for base in [16, 32, 128, 256, 512] {
        for escala in [1, 2] {
            let px = base * escala
            let ctx = bitmap(px, px)
            // Hasta 64 px, la variante reducida y casi a todo el ancho de la caja: a 16 px cada píxel cuenta.
            dibujarIcono(ctx, px <= 64 ? reducida : normal, escala: px <= 64 ? 0.95 : 0.9, marca)
            let nombre = escala == 1 ? "icon_\(base)x\(base).png" : "icon_\(base)x\(base)@2x.png"
            guardarPNG(ctx, iconset.appendingPathComponent(nombre))
            if let pngs, [16, 32, 64, 1024].contains(px) && (escala == 1 || px == 1024 || px == 64) {
                guardarPNG(ctx, pngs.appendingPathComponent("icono_\(px).png"))
            }
        }
    }
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
    p.arguments = ["-c", "icns", iconset.path, "-o", destino.path]
    try! p.run(); p.waitUntilExit()
    precondition(p.terminationStatus == 0, "iconutil falló")
    try? FileManager.default.removeItem(at: iconset)
    print("escrito \(destino.lastPathComponent)")
}

// ── Contraste (WCAG 2) para validar la paleta (§4.4) ─────────────────────────────────────────────────────────────────
func luminancia(_ c: Color) -> Double {
    let v = Int(c.hex.dropFirst(), radix: 16)!
    func lin(_ c8: Int) -> Double {
        let x = Double(c8) / 255
        return x <= 0.04045 ? x / 12.92 : pow((x + 0.055) / 1.055, 2.4)
    }
    let r: Double = lin((v >> 16) & 255), g: Double = lin((v >> 8) & 255), b: Double = lin(v & 255)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
func contraste(_ a: Color, _ b: Color) -> Double {
    let (x, y) = (luminancia(a), luminancia(b))
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)
}

// ── Salida ───────────────────────────────────────────────────────────────────────────────────────────────────────────
let raiz = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "brand")
let fm = FileManager.default

// CedarScan (cedarcreeks/CedarScan, público): su icono, el símbolo para el README (marfil y carbón, para los temas claro y
// oscuro de GitHub) y nada de logotipo con letras: SF Pro no vale para un logotipo publicado (ver «Pendiente»).
if let i = CommandLine.arguments.firstIndex(of: "--cedarscan"), i + 1 < CommandLine.arguments.count {
    let dir = URL(fileURLWithPath: CommandLine.arguments[i + 1])
    try! fm.createDirectory(at: dir, withIntermediateDirectories: true)
    icono(dir.appendingPathComponent("CedarScan.icns"), .cedarscan, pngs: dir)
    for (nombre, cp) in [("symbol_light", charcoal), ("symbol_dark", ivory)] {
        let ctx = bitmap(512, 512)
        dibujarSimboloEscaneo(ctx, pez: cp, placa: cedar, luz: cp, normal, rayas: true)
        guardarPNG(ctx, dir.appendingPathComponent("\(nombre).png")); print("escrito \(nombre).png")
    }
    exit(0)
}
// Fujilink, la app aparte que trae las fotos de la cámara.
if let i = CommandLine.arguments.firstIndex(of: "--fujilink"), i + 1 < CommandLine.arguments.count {
    let dir = URL(fileURLWithPath: CommandLine.arguments[i + 1])
    try! fm.createDirectory(at: dir, withIntermediateDirectories: true)
    icono(dir.appendingPathComponent("Fujilink.icns"), .fujilink, pngs: dir)
    exit(0)
}
for sub in ["svg", "pdf", "png"] { try! fm.createDirectory(at: raiz.appendingPathComponent(sub), withIntermediateDirectories: true) }
func escribir(_ texto: String, _ nombre: String) {
    try! texto.write(to: raiz.appendingPathComponent(nombre), atomically: true, encoding: .utf8); print("escrito \(nombre)")
}

escribir(svg(simboloSVG(pez: charcoal, placa: cedar, normal, id: "s"), titulo: "CedarLabs"), "svg/simbolo.svg")
escribir(svg(simboloSVG(pez: charcoal, placa: charcoal, normal, id: "m"), titulo: "CedarLabs, monocromo"), "svg/simbolo_mono.svg")
escribir(svg(simboloSVG(pez: ivory, placa: cedar, normal, id: "i"), fondo: charcoal, titulo: "CedarLabs, invertido"), "svg/simbolo_invertido.svg")
escribir(svg(simboloSVG(pez: charcoal, placa: cedar, reducida, id: "r"), titulo: "CedarLabs, reducido"), "svg/simbolo_reducido.svg")

// Logotipo horizontal: el símbolo y el nombre en la tipografía del sistema (la definitiva, pendiente: docs/PENDIENTES).
let logoSVG = """
<g transform="translate(0 0) scale(0.5)">\(simboloSVG(pez: charcoal, placa: cedar, normal, id: "h"))</g>
<text x="540" y="315" font-family="-apple-system, BlinkMacSystemFont, 'SF Pro Display', 'Helvetica Neue', Arial, sans-serif" font-size="150" font-weight="600" letter-spacing="-2" fill="\(charcoal.hex)">Cedar<tspan fill="\(cedar.hex)">Labs</tspan></text>
"""
escribir(svg(logoSVG, ancho: 1360, alto: 512, titulo: "CedarLabs"), "svg/logotipo_horizontal.svg")

// PNG del símbolo en sus variantes, y PDF vectorial maestro.
for (nombre, cp, cpl, fondo, v) in [("simbolo", charcoal, cedar, nil, normal), ("simbolo_mono", charcoal, charcoal, nil, normal),
                                    ("simbolo_invertido", ivory, cedar, Optional(charcoal), normal),
                                    ("simbolo_reducido", charcoal, cedar, nil, reducida)] as [(String, Color, Color, Color?, Variante)] {
    let ctx = bitmap(1024, 1024)
    if let fondo { ctx.setFillColor(fondo.cg); ctx.fill(CGRect(x: 0, y: 0, width: 1024, height: 1024)) }
    dibujarSimbolo(ctx, pez: cp, placa: cpl, v)
    guardarPNG(ctx, raiz.appendingPathComponent("png/\(nombre)_1024.png")); print("escrito png/\(nombre)_1024.png")
}
// El invertido, sin fondo propio: para fondos oscuros (el visor, la barra lateral en modo oscuro), donde el pez carbón se
// pierde (mirado en la app el 15-dic).
for (nombre, cp) in [("simbolo", charcoal), ("simbolo_invertido", ivory)] {
    var caja = CGRect(x: 0, y: 0, width: 1024, height: 1024)
    let url = raiz.appendingPathComponent("pdf/\(nombre).pdf")
    let ctx = CGContext(url as CFURL, mediaBox: &caja, [kCGPDFContextCreator: "brand/generar.swift"] as CFDictionary)!
    ctx.beginPDFPage(nil)
    ctx.translateBy(x: 0, y: 1024); ctx.scaleBy(x: 1, y: -1)
    dibujarSimbolo(ctx, pez: cp, placa: cedar, normal)
    ctx.endPDFPage(); ctx.closePDF(); print("escrito pdf/\(nombre).pdf")
}

// Logotipo horizontal en PNG (el texto con CoreText, en la fuente del sistema).
do {
    let (w, h) = (1360, 512)
    let ctx = bitmap(w, h, lienzo: 512)
    ctx.saveGState(); ctx.scaleBy(x: 0.5, y: 0.5); dibujarSimbolo(ctx, pez: charcoal, placa: cedar, normal); ctx.restoreGState()
    let fuente = CTFontCreateUIFontForLanguage(.emphasizedSystem, 150, nil)!
    let texto = NSMutableAttributedString(string: "CedarLabs", attributes: [
        NSAttributedString.Key(kCTFontAttributeName as String): fuente,
        NSAttributedString.Key(kCTForegroundColorAttributeName as String): charcoal.cg,
        NSAttributedString.Key(kCTKernAttributeName as String): -2])
    texto.addAttribute(NSAttributedString.Key(kCTForegroundColorAttributeName as String), value: cedar.cg, range: NSRange(location: 5, length: 4))
    ctx.saveGState(); ctx.translateBy(x: 540, y: 315); ctx.scaleBy(x: 1, y: -1)
    ctx.textPosition = .zero; CTLineDraw(CTLineCreateWithAttributedString(texto), ctx); ctx.restoreGState()
    guardarPNG(ctx, raiz.appendingPathComponent("png/logotipo_horizontal.png")); print("escrito png/logotipo_horizontal.png")
}

// Icono de macOS: iconset y .icns con iconutil.
icono(raiz.appendingPathComponent("CedarLabs.icns"), .cedarlabs, pngs: raiz.appendingPathComponent("png"))

print(String(format: "contraste: carbón/marfil %.2f · cedro/marfil %.2f · carbón/cedro %.2f · marfil/cedro %.2f",
             contraste(charcoal, ivory), contraste(cedar, ivory), contraste(charcoal, cedar), contraste(ivory, cedar)))
