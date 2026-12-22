// Genera las imágenes de prueba de engine/fixtures con ImageIO (un codificador que no es el del motor: así las pruebas
// ven ficheros como los que llegan de fuera). Contenido sintético y determinista; sin fotos de terceros.
// Uso: swift scripts/generar_fixtures.swift engine/fixtures
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let dir = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "engine/fixtures")
let (w, h) = (240, 160)

/// Valor determinista de un canal: degradados cruzados con un parche de recorte arriba a la izquierda y negro abajo.
func valor(_ x: Int, _ y: Int, _ c: Int, _ max: Int) -> Int {
    if x < 16 && y < 16 { return max }
    if x < 16 && y >= h - 16 { return 0 }
    let fx = Double(x) / Double(w - 1), fy = Double(y) / Double(h - 1)
    let v = [fx, fy, 0.5 * (fx + (1 - fy))][c % 3]
    return Int((v * Double(max)).rounded())
}

func imagen(_ espacio: CGColorSpace, bits: Int, canales: Int) -> CGImage {
    let comp = canales == 1 ? 1 : 4
    let bpr = w * comp * bits / 8
    var datos = Data(count: bpr * h)
    datos.withUnsafeMutableBytes { (p: UnsafeMutableRawBufferPointer) in
        for y in 0..<h {
            for x in 0..<w {
                for c in 0..<comp {
                    let i = y * w * comp + x * comp + c
                    let v = (comp == 4 && c == 3) ? (1 << bits) - 1 : valor(x, y, c, (1 << bits) - 1)
                    if bits == 16 { p.storeBytes(of: UInt16(v).littleEndian, toByteOffset: i * 2, as: UInt16.self) }
                    else { p.storeBytes(of: UInt8(v), toByteOffset: i, as: UInt8.self) }
                }
            }
        }
    }
    let info: UInt32 = (canales == 1 ? CGImageAlphaInfo.none.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue)
        | (bits == 16 ? CGBitmapInfo.byteOrder16Little.rawValue : 0)
    let prov = CGDataProvider(data: datos as CFData)!
    return CGImage(width: w, height: h, bitsPerComponent: bits, bitsPerPixel: bits * comp, bytesPerRow: bpr,
                   space: espacio, bitmapInfo: CGBitmapInfo(rawValue: info), provider: prov, decode: nil,
                   shouldInterpolate: false, intent: .defaultIntent)!
}

func escribir(_ img: CGImage, _ nombre: String, _ tipo: UTType, _ props: [CFString: Any] = [:]) {
    let url = dir.appendingPathComponent(nombre)
    let d = CGImageDestinationCreateWithURL(url as CFURL, tipo.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(d, img, props as CFDictionary)
    precondition(CGImageDestinationFinalize(d), "no se escribió \(nombre)")
    print("escrita \(nombre)")
}

let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!
let adobe = CGColorSpace(name: CGColorSpace.adobeRGB1998)!
let gris = CGColorSpace(name: CGColorSpace.genericGrayGamma2_2)!

escribir(imagen(p3, bits: 16, canales: 3), "p3_16.tif", .tiff)
escribir(imagen(adobe, bits: 8, canales: 3), "adobe_8.tif", .tiff,
         [kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFCompression: 5]])  // LZW
escribir(imagen(srgb, bits: 8, canales: 3), "srgb_8.png", .png)
escribir(imagen(gris, bits: 16, canales: 1), "gris_16.png", .png)
escribir(imagen(srgb, bits: 8, canales: 3), "srgb_q90.jpg", .jpeg, [kCGImageDestinationLossyCompressionQuality: 0.9])

// Metadatos conocidos (I12, M1–M5 de docs/TESTING.md): como los de un escáner y los de una cámara.
escribir(imagen(srgb, bits: 16, canales: 3), "meta_escaner.tif", .tiff, [
    kCGImagePropertyDPIWidth: 3200, kCGImagePropertyDPIHeight: 3200,
    kCGImagePropertyTIFFDictionary: [
        kCGImagePropertyTIFFMake: "EPSON", kCGImagePropertyTIFFModel: "Perfection V100",
        kCGImagePropertyTIFFSoftware: "Epson Scan 2", kCGImagePropertyTIFFArtist: "Laboratorio Cedar",
        kCGImagePropertyTIFFCopyright: "© 2026 Laboratorio Cedar", kCGImagePropertyTIFFImageDescription: "Carrete 7, fotograma 12",
        kCGImagePropertyTIFFDateTime: "2026:12:16 10:30:00",
    ],
])
escribir(imagen(srgb, bits: 8, canales: 3), "meta_camara.jpg", .jpeg, [
    kCGImageDestinationLossyCompressionQuality: 0.9,
    kCGImagePropertyOrientation: 6,
    kCGImagePropertyDPIWidth: 300, kCGImagePropertyDPIHeight: 300,
    kCGImagePropertyTIFFDictionary: [
        kCGImagePropertyTIFFMake: "Nikon", kCGImagePropertyTIFFModel: "FM2",
        kCGImagePropertyTIFFArtist: "Laboratorio Cedar", kCGImagePropertyTIFFCopyright: "© 2026 Laboratorio Cedar",
    ],
    kCGImagePropertyExifDictionary: [
        kCGImagePropertyExifDateTimeOriginal: "2026:06:21 19:05:30", kCGImagePropertyExifExposureTime: 1.0 / 250.0,
        kCGImagePropertyExifFNumber: 8.0, kCGImagePropertyExifISOSpeedRatings: [400], kCGImagePropertyExifFocalLength: 50.0,
        kCGImagePropertyExifLensModel: "Nikkor 50mm f/1.8",
    ],
    kCGImagePropertyGPSDictionary: [
        kCGImagePropertyGPSLatitude: 40.4168, kCGImagePropertyGPSLatitudeRef: "N",
        kCGImagePropertyGPSLongitude: 3.7038, kCGImagePropertyGPSLongitudeRef: "W",
    ],
    kCGImagePropertyIPTCDictionary: [
        kCGImagePropertyIPTCObjectName: "Puerta del Sol", kCGImagePropertyIPTCKeywords: ["Madrid", "carrete 7"],
        kCGImagePropertyIPTCCaptionAbstract: "Prueba de metadatos",
    ],
])
