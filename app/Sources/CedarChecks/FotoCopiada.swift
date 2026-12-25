import CedarKit
import CoreGraphics
import Foundation
import ImageIO

/// Copiar la foto revelada (T095, DT138): el PNG, contra exportar lo mismo por el camino de siempre.
func comprobarFotoCopiada(_ fixtures: URL) {
    seccion("copiar la foto revelada (T095)")
    let fm = FileManager.default, d = fm.temporaryDirectory.appendingPathComponent("copiada-\(getpid())")
    defer { try? fm.removeItem(at: d) }
    func leer(_ s: CGImageSource?) -> (img: CGImage, props: [CFString: Any])? {
        guard let s, let i = CGImageSourceCreateImageAtIndex(s, 0, nil) else { return nil }
        return (i, CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any] ?? [:])
    }
    func temporales() -> Int { ((try? fm.contentsOfDirectory(atPath: fm.temporaryDirectory.path)) ?? []).count { $0.hasPrefix("cedar_copiar_\(getpid())_") } }
    do {
        try fm.createDirectory(at: d, withIntermediateDirectories: true)
        let habia = temporales(), srgb = CGColorSpace(name: CGColorSpace.sRGB)!
        // Una de 4.200 × 2.800, con detalle, para que haya que reducirla; en Display P3.
        let ancho = 4200, alto = 2800, grande = d.appendingPathComponent("grande.tif")
        var px = [UInt8](repeating: 255, count: ancho * alto * 4)
        for y in 0..<alto { for x in 0..<ancho {
            let i = (y * ancho + x) * 4
            px[i] = UInt8(40 + 170 * x / ancho); px[i + 1] = UInt8(60 + 120 * y / alto); px[i + 2] = UInt8(50 + (x / 30 + y / 30) % 2 * 90)
        } }
        guard let c = CGContext(data: &px, width: ancho, height: alto, bitsPerComponent: 8, bytesPerRow: ancho * 4, space: CGColorSpace(name: CGColorSpace.displayP3)!,
                                bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue), let img = c.makeImage(),
              let w = CGImageDestinationCreateWithURL(grande as CFURL, "public.tiff" as CFString, 1, nil) else { return exige(false, "sin foto grande") }
        CGImageDestinationAddImage(w, img, nil)
        exige(CGImageDestinationFinalize(w), "la foto grande no se escribe")

        var vistas = 0
        for u in [fixtures.appendingPathComponent("meta_camara.jpg"), fixtures.appendingPathComponent("p3_16.tif"), grande] {
            let s = try SesionMotor(ruta: u.path), base = try DocumentoRevelado.neutro().fijando("light.exposure", 0.6), n = u.lastPathComponent
            let recortado = try base.recortando("crop.set", #"{"rect": [0.1, 0.2, 0.7, 0.9]}"#, ancho: s.info.width, alto: s.info.height)
            for (que, doc) in [("0.2", Documento.proceso2(base)), ("0.2 recortada", .proceso2(recortado)), ("0.1", .proceso1(.neutro))] {
                let png = try FotoCopiada.png(s, doc), fuente = CGImageSourceCreateWithData(png as CFData, nil)
                guard let (copia, props) = leer(fuente) else { exige(false, "\(n), \(que): no se lee"); continue }
                exige(fuente.flatMap(CGImageSourceGetType) as String? == "public.png" && copia.bitsPerComponent == 8 && copia.colorSpace?.name == CGColorSpace.sRGB,
                      "\(n), \(que): no es un PNG de 8 bits en sRGB (\(String(describing: copia.colorSpace?.name)))")
                exige(props[kCGImagePropertyGPSDictionary] == nil && (props[kCGImagePropertyExifDictionary] as? [CFString: Any])?[kCGImagePropertyExifDateTimeOriginal] == nil
                      && (props[kCGImagePropertyTIFFDictionary] as? [CFString: Any])?[kCGImagePropertyTIFFMake] == nil, "\(n), \(que): lleva los datos de la foto")
                // El juez: la foto entera, exportada sin receta (la de 0.1, en su espacio) y reducida aparte.
                let t = d.appendingPathComponent("\(vistas).tif")
                _ = try s.exportar(doc, a: t.path, formato: .tiff16, espacio: que == "0.1" ? nil : .srgb)
                guard let (entera, _) = leer(CGImageSourceCreateWithURL(t as CFURL, nil)) else { exige(false, "\(n), \(que): sin juez"); continue }
                let lado = max(entera.width, entera.height), k = min(1, 3000 / Double(lado))
                exige(max(copia.width, copia.height) == min(lado, 3000)
                      && abs(Double(min(copia.width, copia.height)) - Double(min(entera.width, entera.height)) * k) <= 1, "\(n), \(que): mide \(copia.width) × \(copia.height), de \(entera.width) × \(entera.height)")
                func en(_ i: CGImage, _ w: Int, _ h: Int) -> CGContext {
                    let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: srgb, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
                    c.interpolationQuality = .high
                    c.draw(i, in: CGRect(x: 0, y: 0, width: w, height: h))
                    return c
                }
                // Primero a sRGB y después en pequeño, las dos: al revés, lo que no cabe en sRGB se recorta ya promediado.
                func chica(_ i: CGImage) -> [Int] {
                    let c = en(en(i, i.width, i.height).makeImage()!, 150, 100)
                    return UnsafeRawBufferPointer(start: c.data!, count: 60_000).map { Int($0) }
                }
                // Medido el 25-dic: la copia, de 0 a 0,62 (reduce el motor y no el sistema); con el perfil cambiado, de 9,2 a 15,8.
                let media = Double(zip(chica(copia), chica(entera)).map { abs($0 - $1) }.reduce(0, +)) / 45_000
                exige(media < 2, "\(n), \(que): se aparta de la exportada \(media) niveles de media")
                vistas += 1
            }
        }
        exige(vistas == 9, "se miraron \(vistas) de 9")
        exige(temporales() == habia, "quedan temporales de copiar")
    } catch { exige(false, "copiar la foto: \(error)") }
}
