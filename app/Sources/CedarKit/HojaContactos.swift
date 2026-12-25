import CoreGraphics
import CoreText
import Foundation
import ImageIO

/// La hoja de contactos de un carrete, en PDF (T077): todas sus fotos reveladas, en orden y con su número debajo. Aquí está el
/// reparto en la página y el dibujo; las fotos llegan ya exportadas por el motor.
public enum HojaContactos {
    /// Una foto de la hoja: su imagen (`nil` si no se pudo revelar) y lo que se lee debajo.
    public struct Foto: Sendable {
        public var imagen: URL?
        public var pie: String
        public init(imagen: URL?, pie: String) { self.imagen = imagen; self.pie = pie }
    }

    /// Las medidas, en puntos de PDF (72 por pulgada).
    static let margen = 28.0, separacion = 6.0, altoPie = 13.0, altoCabecera = 44.0, altoNumeroDePagina = 14.0
    static let columnas = 3...7
    /// El lado mayor con que se revela cada foto: a 36 mm de ancho son más de 500 ppp, para poder acercarse en la pantalla.
    public static let ladoMayor = 800

    /// Dónde va una foto: la página, el sitio exacto de la imagen y la línea de debajo, con el origen abajo.
    public struct Casilla: Equatable, Sendable {
        public let pagina: Int
        public let marco: CGRect
        public let pie: CGRect
    }

    /// Reparte las fotos según sus formas (el ancho y el alto en píxeles; `nil`, la que no se pudo revelar, como una de 3:2): con las
    /// menos columnas, o sea lo más grandes, que las dejen en una página; si ni con siete caben, en varias. Todas con el mismo
    /// lado mayor; cada fila es tan alta como su foto más alta, y las fotos se apoyan en su número.
    public static func casillas(_ formas: [CGSize?], papel: CGSize) -> [Casilla] {
        guard !formas.isEmpty else { return [] }
        let ancho = papel.width - 2 * margen, arriba = papel.height - margen - altoCabecera, abajo = margen + altoNumeroDePagina
        func reparto(_ columnas: Int) -> [Casilla] {
            let lado = (ancho - Double(columnas - 1) * separacion) / Double(columnas)
            var out: [Casilla] = [], pagina = 0, y = arriba
            for primera in stride(from: 0, to: formas.count, by: columnas) {
                let fila = formas[primera..<min(primera + columnas, formas.count)].map { f -> CGSize in
                    let f = f ?? CGSize(width: 3, height: 2), k = lado / max(f.width, f.height)
                    return CGSize(width: f.width * k, height: f.height * k)
                }
                let alto = fila.map(\.height).max() ?? 0
                if y < arriba, y - alto - altoPie < abajo { pagina += 1; y = arriba }
                let base = y - alto
                for (i, s) in fila.enumerated() {
                    let x = margen + Double(i) * (lado + separacion)
                    out.append(Casilla(pagina: pagina, marco: CGRect(x: x + (lado - s.width) / 2, y: base, width: s.width, height: s.height),
                                       pie: CGRect(x: x, y: base - altoPie, width: lado, height: altoPie)))
                }
                y = base - altoPie - separacion
            }
            return out
        }
        for c in columnas.dropLast() {
            let r = reparto(c)
            if r.last?.pagina == 0 { return r }
        }
        return reparto(columnas.upperBound)
    }

    /// Con qué se exporta cada foto para la hoja: JPEG en sRGB, sin ampliar y sin sus metadatos (el PDF no debe llevar dónde se hizo).
    public static func receta() throws -> RecetaExportacion {
        var c = try CamposExportacion(parametros: #"{"format":"jpeg","quality":90,"colorSpace":"srgb"}"#)
        c.tamano = CamposExportacion.Tamano(modo: "longEdge", valor: Double(ladoMayor))
        c.metadatos = "none"
        return RecetaExportacion(nombre: "Hoja de contactos", parametros: c.parametros)
    }

    /// La de un revelado de 0.1, que sólo se exporta entero y en el espacio de su original: la reduce la propia hoja.
    public static func recetaAntigua() throws -> RecetaExportacion {
        var c = try CamposExportacion(parametros: #"{"format":"jpeg","quality":90,"colorSpace":"original"}"#)
        c.metadatos = "none"
        return RecetaExportacion(nombre: "Hoja de contactos (0.1)", parametros: c.parametros)
    }

    /// Escribe la hoja en `destino`. Se hace entera en un temporal de la misma carpeta y sólo entonces ocupa su sitio: si algo
    /// falla, lo que hubiera ahí sigue como estaba.
    public static func escribir(titulo: String, datos: String, fotos: [Foto], papel: CGSize, en destino: URL) throws {
        guard !fotos.isEmpty else { throw CedarError(codigo: 99, mensaje: "La hoja de contactos no tiene ninguna foto") }
        let imagenes = try fotos.map { try $0.imagen.map(imagen) }
        let temporal = destino.deletingLastPathComponent().appendingPathComponent(".\(UUID().uuidString).pdf")
        defer { try? FileManager.default.removeItem(at: temporal) }
        var caja = CGRect(origin: .zero, size: papel)
        let info = [kCGPDFContextTitle: titulo, kCGPDFContextCreator: "CedarLabs"] as CFDictionary
        guard let pdf = CGContext(temporal as CFURL, mediaBox: &caja, info) else {
            throw CedarError(codigo: 99, mensaje: "No se puede escribir en \(destino.deletingLastPathComponent().path)")
        }
        let sitio = casillas(imagenes.map { $0.map { CGSize(width: $0.width, height: $0.height) } }, papel: papel)
        let paginas = (sitio.last?.pagina ?? 0) + 1
        for p in 0..<paginas {
            pdf.beginPDFPage(nil)
            let arriba = papel.height - margen, ancho = papel.width - 2 * margen
            texto(titulo, en: CGRect(x: margen, y: arriba - 18, width: ancho, height: 18), cuerpo: 14, negrita: true, en: pdf)
            texto(datos, en: CGRect(x: margen, y: arriba - 33, width: ancho, height: 13), cuerpo: 9, gris: 0.35, en: pdf)
            for ((f, img), c) in zip(zip(fotos, imagenes), sitio) where c.pagina == p {
                if let img { pdf.draw(img, in: c.marco) } else {
                    pdf.setStrokeColor(gray: 0.6, alpha: 1)
                    pdf.setLineWidth(0.5)
                    pdf.stroke(c.marco.insetBy(dx: 0.25, dy: 0.25))
                    texto("No se pudo revelar", en: CGRect(x: c.marco.minX, y: c.marco.midY - 5, width: c.marco.width, height: 10),
                          cuerpo: 7, gris: 0.35, centrado: true, en: pdf)
                }
                texto(f.pie, en: c.pie, cuerpo: 8, centrado: true, en: pdf)
            }
            if paginas > 1 {
                texto("\(p + 1) de \(paginas)", en: CGRect(x: margen, y: margen, width: ancho, height: 10), cuerpo: 8, gris: 0.35, centrado: true, en: pdf)
            }
            pdf.endPDFPage()
        }
        pdf.closePDF()
        guard let d = CGPDFDocument(temporal as CFURL), d.numberOfPages == paginas else {
            throw CedarError(codigo: 99, mensaje: "No se pudo escribir la hoja entera (¿queda sitio en el disco?)")
        }
        if FileManager.default.fileExists(atPath: destino.path) {
            _ = try FileManager.default.replaceItemAt(destino, withItemAt: temporal)
        } else {
            try FileManager.default.moveItem(at: temporal, to: destino)
        }
    }

    /// El JPEG tal cual: el PDF lleva los mismos bytes que se exportaron, sin comprimirlos otra vez. Uno más grande que `ladoMayor`
    /// se reduce antes, en sRGB: entero, el de un escaneo son decenas de megas para una casilla de cuatro centímetros.
    private static func imagen(_ u: URL) throws -> CGImage {
        func leer(_ d: CGDataProvider?) -> CGImage? { d.flatMap { CGImage(jpegDataProviderSource: $0, decode: nil, shouldInterpolate: true, intent: .defaultIntent) } }
        guard let i = leer(CGDataProvider(url: u as CFURL)) else { throw CedarError(codigo: 99, mensaje: "No se puede leer la foto revelada \(u.lastPathComponent)") }
        guard max(i.width, i.height) > ladoMayor else { return i }
        let pedido = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: ladoMayor] as CFDictionary
        let datos = NSMutableData()
        guard let s = CGImageSourceCreateWithURL(u as CFURL, nil), let chica = CGImageSourceCreateThumbnailAtIndex(s, 0, pedido),
              let srgb = CGColorSpace(name: CGColorSpace.sRGB),
              let c = CGContext(data: nil, width: chica.width, height: chica.height, bitsPerComponent: 8, bytesPerRow: 0, space: srgb, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { throw CedarError(codigo: 99, mensaje: "No se pudo reducir la foto revelada \(u.lastPathComponent)") }
        c.draw(chica, in: CGRect(x: 0, y: 0, width: chica.width, height: chica.height))
        guard let hecha = c.makeImage(), let d = CGImageDestinationCreateWithData(datos, "public.jpeg" as CFString, 1, nil) else {
            throw CedarError(codigo: 99, mensaje: "No se pudo reducir la foto revelada \(u.lastPathComponent)")
        }
        CGImageDestinationAddImage(d, hecha, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
        guard CGImageDestinationFinalize(d), let r = leer(CGDataProvider(data: datos)) else {
            throw CedarError(codigo: 99, mensaje: "No se pudo reducir la foto revelada \(u.lastPathComponent)")
        }
        return r
    }

    /// Una línea de texto; si no cabe, se corta por el medio con «…» (de un nombre de fichero importan el principio y el número).
    private static func texto(_ s: String, en r: CGRect, cuerpo: Double, negrita: Bool = false, gris: Double = 0, centrado: Bool = false,
                              en pdf: CGContext) {
        guard !s.isEmpty else { return }
        let fuente = CTFontCreateUIFontForLanguage(negrita ? .emphasizedSystem : .system, cuerpo, nil) ?? CTFontCreateWithName("Helvetica" as CFString, cuerpo, nil)
        let atributos = [kCTFontAttributeName: fuente, kCTForegroundColorAttributeName: CGColor(gray: gris, alpha: 1)] as CFDictionary
        func linea(_ t: String) -> CTLine? { CFAttributedStringCreate(nil, t as CFString, atributos).map(CTLineCreateWithAttributedString) }
        guard let entera = linea(s), let puntos = linea("…") else { return }
        let l = CTLineCreateTruncatedLine(entera, r.width, .middle, puntos) ?? entera
        let ancho = CTLineGetTypographicBounds(l, nil, nil, nil)
        pdf.textPosition = CGPoint(x: centrado ? r.midX - ancho / 2 : r.minX, y: r.minY + 3)
        CTLineDraw(l, pdf)
    }
}
