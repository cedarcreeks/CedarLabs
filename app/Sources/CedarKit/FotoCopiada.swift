import CoreGraphics
import Foundation
import ImageIO

/// La foto revelada, para pegarla en otro programa (T095, DT138): un PNG hecho por el camino de exportar, no por el de la pantalla.
public enum FotoCopiada {
    /// El lado mayor, en píxeles, sin ampliar nunca: para un correo, un documento o un mensaje. La foto entera se exporta.
    public static let ladoMayor = 3000

    /// Con qué se exporta: TIFF de 8 bits en sRGB, reducida y sin sus metadatos (lo pegado no debe llevar dónde se hizo).
    static func receta() throws -> RecetaExportacion {
        var c = try CamposExportacion(parametros: #"{"format":"tiff","bitDepth":8,"colorSpace":"srgb"}"#)
        c.tamano = CamposExportacion.Tamano(modo: "longEdge", valor: Double(ladoMayor))
        c.metadatos = "none"
        return RecetaExportacion(nombre: "Copiar la foto", parametros: c.parametros)
    }

    /// La de un revelado de 0.1, que sólo se exporta entero y en el espacio de su original: aquí se reduce y se convierte.
    static func recetaAntigua() throws -> RecetaExportacion {
        var c = try CamposExportacion(parametros: #"{"format":"tiff","bitDepth":8,"colorSpace":"original"}"#)
        c.metadatos = "none"
        return RecetaExportacion(nombre: "Copiar la foto (0.1)", parametros: c.parametros)
    }

    /// El PNG de un revelado. Pasa por un temporal, que no queda.
    public static func png(_ sesion: SesionMotor, _ doc: Documento) throws -> Data {
        let carpeta = FileManager.default.temporaryDirectory.appendingPathComponent("cedar_copiar_\(getpid())_\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: carpeta) }
        let u = carpeta.appendingPathComponent("foto.tif")
        let receta = if case .proceso1 = doc { try recetaAntigua() } else { try receta() }
        _ = try sesion.exportar(doc, a: u.path, receta: receta)
        return try png(de: u)
    }

    /// Un fichero revelado, en PNG: sRGB y como mucho `ladoMayor`. Si ya lo es, con sus mismos píxeles.
    static func png(de u: URL) throws -> Data {
        func fallo(_ que: String) -> CedarError { CedarError(codigo: 99, mensaje: "No se pudo \(que) la foto revelada") }
        guard let s = CGImageSourceCreateWithURL(u as CFURL, nil), let entera = CGImageSourceCreateImageAtIndex(s, 0, nil) else { throw fallo("leer") }
        var img = entera
        if entera.colorSpace?.name != CGColorSpace.sRGB || max(entera.width, entera.height) > ladoMayor {
            let k = min(1, Double(ladoMayor) / Double(max(entera.width, entera.height)))
            let w = max(1, Int((Double(entera.width) * k).rounded())), h = max(1, Int((Double(entera.height) * k).rounded()))
            guard let srgb = CGColorSpace(name: CGColorSpace.sRGB),
                  let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: srgb, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            else { throw fallo("reducir") }
            c.interpolationQuality = .high
            c.draw(entera, in: CGRect(x: 0, y: 0, width: w, height: h))
            guard let hecha = c.makeImage() else { throw fallo("reducir") }
            img = hecha
        }
        let datos = NSMutableData()
        guard let d = CGImageDestinationCreateWithData(datos, "public.png" as CFString, 1, nil) else { throw fallo("copiar") }
        CGImageDestinationAddImage(d, img, nil)
        guard CGImageDestinationFinalize(d) else { throw fallo("copiar") }
        return datos as Data
    }
}
