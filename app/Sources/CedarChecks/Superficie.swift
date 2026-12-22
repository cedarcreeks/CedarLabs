import CedarKit
import CoreGraphics
import Foundation
import IOSurface
import Metal
import QuartzCore

/// T036: la vista que va a la pantalla como `IOSurface`. El juez es el compositor de Core Animation (`CARenderer`, la GPU),
/// no la captura del guion, que dibuja las capas con CoreGraphics: lo que compone con la superficie tiene que ser lo que
/// CoreGraphics dibuja con la imagen en el mismo espacio de color (que es lo que se veía antes).
func comprobarSuperficieVista(_ s: SesionMotor, _ doc: DocumentoRevelado) async {
    seccion("la vista como IOSurface (T036): los mismos píxeles, con su perfil, y la GPU la compone como CoreGraphics dibuja la imagen")
    do {
        let suelta = try s.revelar(doc, ladoMayor: 512)
        exige(SuperficieVista.de(suelta) == nil, "una imagen que no va a la pantalla lleva superficie")
        guard let img = try await Revelador(sesion: s).revelar(doc, ladoMayor: 512)?.imagen, let sup = SuperficieVista.de(img) else {
            exige(false, "la vista del revelador no lleva superficie")
            return
        }
        exige(sup.width == img.width && sup.height == img.height, "la superficie mide \(sup.width) × \(sup.height)")
        exige(sup.pixelFormat == 0x4247_5241, "formato \(sup.pixelFormat)")
        let perfil = sup.attachment(forKey: kIOSurfaceColorSpace as String)
        exige(perfil != nil, "la superficie no dice su espacio de color")
        // Los píxeles, uno a uno: B, G, R y opaco.
        let datos = img.dataProvider!.data! as Data
        var distintos = 0, transparentes = 0
        sup.lock(options: .readOnly, seed: nil)
        let b = sup.baseAddress.assumingMemoryBound(to: UInt8.self)
        datos.withUnsafeBytes { o in
            for y in 0..<img.height {
                for x in 0..<img.width {
                    let i = y * img.bytesPerRow + x * 4, j = y * sup.bytesPerRow + x * 4
                    if o[i] != b[j + 2] || o[i + 1] != b[j + 1] || o[i + 2] != b[j] { distintos += 1 }
                    if b[j + 3] != 255 { transparentes += 1 }
                }
            }
        }
        sup.unlock(options: .readOnly, seed: nil)
        exige(distintos == 0, "\(distintos) píxeles distintos de los de la imagen")
        exige(transparentes == 0, "\(transparentes) píxeles sin opacidad entera")
        // Compuesta por la GPU en sRGB y en Display P3: el color va convertido, y la imagen, derecha.
        for nombre in [CGColorSpace.displayP3, CGColorSpace.sRGB] {
            let cs = CGColorSpace(name: nombre)!
            guard let g = compuesta(sup, ancho: img.width, alto: img.height, en: cs) else { exige(false, "sin CARenderer"); return }
            let r = dibujada(img, en: cs)
            var peor = 0, suma = 0
            for i in 0..<(img.width * img.height * 4) where i % 4 != 3 {
                let d = abs(Int(g[i]) - Int(r[i]))
                peor = max(peor, d)
                suma += d
            }
            let media = Double(suma) / Double(img.width * img.height * 3)
            exige(peor <= 2 && media < 0.5, "\(nombre): la GPU difiere hasta \(peor) niveles (media \(media))")
            print("  \(nombre): máximo \(peor), media \((media * 1000).rounded() / 1000)")
        }
    } catch { exige(false, "la vista como superficie: \(error)") }
}

/// La imagen dibujada por CoreGraphics en `cs`, RGBA de 8 bits de arriba abajo.
private func dibujada(_ img: CGImage, en cs: CGColorSpace) -> [UInt8] {
    var px = [UInt8](repeating: 0, count: img.width * img.height * 4)
    px.withUnsafeMutableBytes { p in
        let c = CGContext(data: p.baseAddress, width: img.width, height: img.height, bitsPerComponent: 8, bytesPerRow: img.width * 4,
                          space: cs, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        c.interpolationQuality = .none
        c.draw(img, in: CGRect(x: 0, y: 0, width: img.width, height: img.height))
    }
    return px
}

/// La superficie como contenido de una capa, compuesta por Core Animation a tamaño real en una textura de Metal en `cs`.
private func compuesta(_ s: IOSurface, ancho: Int, alto: Int, en cs: CGColorSpace) -> [UInt8]? {
    guard let gpu = MTLCreateSystemDefaultDevice(), let cola = gpu.makeCommandQueue() else { return nil }
    let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: ancho, height: alto, mipmapped: false)
    d.usage = [.renderTarget, .shaderRead]
    d.storageMode = .shared
    guard let t = gpu.makeTexture(descriptor: d) else { return nil }
    let r = CARenderer(mtlTexture: t, options: [kCARendererColorSpace: cs, kCARendererMetalCommandQueue: cola])
    let marco = CGRect(x: 0, y: 0, width: ancho, height: alto)
    let capa = CALayer()
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    capa.frame = marco
    capa.contents = s
    capa.contentsGravity = .resize
    r.layer = capa
    r.bounds = marco
    CATransaction.commit()
    CATransaction.flush()
    r.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
    r.addUpdate(marco)
    r.render()
    r.endFrame()
    // Todo lo encolado antes que esto ya ha acabado cuando acaba esto.
    let b = cola.makeCommandBuffer()
    b?.commit()
    b?.waitUntilCompleted()
    var px = [UInt8](repeating: 0, count: ancho * alto * 4)
    t.getBytes(&px, bytesPerRow: ancho * 4, from: MTLRegionMake2D(0, 0, ancho, alto), mipmapLevel: 0)
    // Metal da la textura con el origen de la capa abajo: de arriba abajo, como CoreGraphics.
    var derecha = [UInt8](repeating: 0, count: px.count)
    for y in 0..<alto { derecha.replaceSubrange((y * ancho * 4)..<((y + 1) * ancho * 4), with: px[((alto - 1 - y) * ancho * 4)..<((alto - y) * ancho * 4)]) }
    return derecha
}
