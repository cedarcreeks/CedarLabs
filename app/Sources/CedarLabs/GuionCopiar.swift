import AppKit
import CedarKit
import ImageIO

/// Copiar la foto revelada (T095, DT138), por el menú y con el portapapeles del guion: nunca el del Mac.
extension Guion {
    func copiarFotoT095(_ m: Modelo) async {
        let delMac = NSPasteboard.general.changeCount
        exige(m.portapapelesMac !== NSPasteboard.general && m.portapapelesMac.name != NSPasteboard.general.name, "copiar: el ensayo usa el portapapeles del Mac")
        await conCopias(m, [("copiar_a.jpg", "srgb_q90.jpg"), ("copiar_b.tif", "p3_16.tif")]) { _ in await copiarDos(m) }
        exige(NSPasteboard.general.changeCount == delMac, "copiar: ha cambiado el portapapeles del Mac, o alguien ha copiado algo en medio")
        m.portapapelesMac.clearContents()
    }

    private func copiarDos(_ m: Modelo) async {
        let p = m.portapapelesMac
        guard let a = m.fotos.first(where: { $0.nombre == "copiar_a.jpg" }), let b = m.fotos.first(where: { $0.nombre == "copiar_b.tif" }) else { return exige(false, "copiar: faltan las copias") }
        func pegada() -> CGImage? { p.data(forType: .png).flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }.flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) } }
        func copiar(_ que: String, _ f: Foto) async -> CGImage? {
            p.clearContents()
            guard elegirEnMenus(["Edición", "Copiar la foto"]) || elegirEnMenus(["Edit", "Copiar la foto"]) else { exige(false, "copiar, \(que): no está en el menú"); return nil }
            exige(m.nota?.hasPrefix("Copiando «\(f.nombre)»") == true, "copiar, \(que): mientras, dice «\(m.nota ?? "-")»")
            exige(await esperar(tope: 15) { p.data(forType: .png) != nil } != nil, "copiar, \(que): no llega al portapapeles")
            exige(await esperar(tope: 1) { m.nota == "Copiada «\(f.nombre)»" } != nil, "copiar, \(que): al acabar dice «\(m.nota ?? "-")»")
            exige(NSImage(pasteboard: p) != nil, "copiar, \(que): otro programa no podría pegarla")
            return pegada()
        }
        /// Es la que se ve, punto a punto (caben enteras). Sin contar los colores que no existen en sRGB: al exportar, el motor los lleva al más
        /// parecido, y aquí el sistema los recorta.
        func seAparta(_ i: CGImage?, _ que: String) {
            guard let i, let v = m.editada, i.width == v.width, i.height == v.height else { return exige(false, "copiar, \(que): sin imagen, o de otro tamaño") }
            func puntos(_ x: CGImage) -> [Int] {
                let c = CGContext(data: nil, width: x.width, height: x.height, bitsPerComponent: 8, bytesPerRow: x.width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
                c.draw(x, in: CGRect(x: 0, y: 0, width: x.width, height: x.height))
                return UnsafeRawBufferPointer(start: c.data!, count: x.width * x.height * 4).map { Int($0) }
            }
            let a = puntos(i), b = puntos(v)
            var suma = 0, n = 0
            for k in stride(from: 0, to: a.count, by: 4) where (0..<3).allSatisfy({ b[k + $0] > 0 && b[k + $0] < 255 }) {
                n += 3
                for q in 0..<3 { suma += abs(a[k + q] - b[k + q]) }
            }
            let media = Double(suma) / Double(max(n, 1))
            exige(n * 4 > a.count / 2 && media < 1.5, "copiar, \(que): no es la que se ve (se aparta \(media) niveles de media en \(n / 3) puntos de \(a.count / 4))")
        }
        for (f, espacio) in [(a, Modelo.Espacio.darkroom), (b, .studio)] {
            m.espacio = .darkroom
            if m.seleccion != f.id { await m.seleccionar(f.id) }
            exige(await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento } != nil, "copiar: \(f.nombre) no se abre")
            await finDeEvento("abierta")
            m.espacio = espacio
            await finDeEvento("espacio")
            let antes = await copiar("\(f.nombre) sin tocar", f)
            seAparta(antes, "\(f.nombre) sin tocar")
            if espacio == .darkroom { await capturar("99_copiada") }
            // Con lo que se le acaba de hacer, aunque la pantalla no lo haya dibujado todavía.
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { exige(false, "copiar: sin exposición"); continue }
            let d = m.documento
            m.previsualizar(c, enseñado: 0.7)
            m.confirmar(c, desde: d)
            let luego = await copiar("\(f.nombre) más clara", f)
            exige(await esperar(tope: 6) { m.documentoVisto == m.documento } != nil, "copiar: no se ve la aclarada")
            seAparta(luego, "\(f.nombre) más clara")
            exige(luego != nil && bytes(luego) != bytes(antes), "copiar: \(f.nombre) sale como antes de aclararla")
            undo?.undo()
            await finDeEvento("deshecho")
        }
        // La nota se va sola, y la de antes no se lleva la siguiente.
        exige(await esperar(tope: 4) { m.nota == nil } != nil, "copiar: la nota se queda: «\(m.nota ?? "")»")
        m.notar("una")
        try? await Task.sleep(for: .milliseconds(1500))
        m.notar("otra")
        try? await Task.sleep(for: .milliseconds(1500))
        exige(m.nota == "otra", "copiar: la nota de antes se lleva la siguiente («\(m.nota ?? "ninguna")»)")
        exige(await esperar(tope: 3) { m.nota == nil } != nil, "copiar: la segunda nota se queda")
        // Lo que se copia después de pedirla es lo que se queda.
        m.copiarFoto()
        p.clearContents()
        p.setString("otra cosa", forType: .string)
        exige(await esperar(tope: 15) { !m.copiandoFoto } != nil && p.string(forType: .string) == "otra cosa" && p.data(forType: .png) == nil, "copiar: se lleva por delante lo copiado después")
        exige(m.nota?.contains("has copiado otra cosa") == true && m.aviso == nil, "copiar: no dice que no la ha copiado: «\(m.nota ?? "-")»")
        paso("copiar_foto_t095", ["ancho": pegada()?.width ?? 0])
    }
}
