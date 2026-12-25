import AppKit
import CedarKit

/// «Recortar al fotograma» (T097): el escaneo de un negativo con margen, torcido y con el portanegativos por un lado, se queda sólo con la
/// foto, en un paso; otra vez no hace nada, y donde no hay margen dice que no y no toca.
extension Guion {
    func fotogramaT097(_ m: Modelo) async {
        await conCopias(m, []) { _ in await fotograma(m) }
    }

    /// Un trozo de película de 35 mm a 600 puntos por pulgada: la base, el fotograma, el de al lado y el portanegativos; con `margen` falso,
    /// sólo lo de dentro.
    private func escribirPelicula(_ url: URL, giro: Double, margen: Bool) throws -> Bool {
        let (w, h) = margen ? (596, 942) : (540, 820)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        rep.size = NSSize(width: Double(w) * 72 / 600, height: Double(h) * 72 / 600)
        let (base, tinte) = ([0.40, 0.147, 0.062], [0.85, 1.0, 1.15]), mm = 600 / 25.4
        let (ancho, largo, paso) = (24.3 * mm, 36.4 * mm, 38.0 * mm)
        let s = sin(giro * .pi / 180), c = cos(giro * .pi / 180)
        // Una mancha por cuadro, de 0 a 1, sin que ninguna fila de cuadros sea toda igual.
        func mancha(_ a: Int, _ b: Int) -> Double {
            let v = sin(Double(a) * 127.1 + Double(b) * 311.7) * 43758.5453
            return v - v.rounded(.down)
        }
        for y in 0..<h {
            for x in 0..<w {
                let (dx, dy) = (Double(x - w / 2), Double(y - h / 2))
                let (u, v) = (Double(w) / 2 + dx * c + dy * s - 13, Double(h) / 2 - dx * s + dy * c - 44)
                let n = (v / paso).rounded(.down), dentro = v - n * paso
                var d = 0.0
                if !margen || ((0..<ancho).contains(u) && dentro < largo) {
                    d = 0.35 + 1.3 * mancha(Int((u + v * 0.13) / 61) + 40 * Int(n + 3), Int((v + u * 0.21) / 47))
                }
                // El portanegativos, derecho aunque la película no lo esté, y su sombra.
                if margen, x < 12 { d += 2.6 } else if margen, x < 15 { d += 1.5 - 0.5 * Double(x - 12) }
                for k in 0..<3 { px[y * rep.bytesPerRow + x * 3 + k] = UInt8(255 * pow(base[k] * pow(10, -d * tinte[k]), 1 / 2.2)) }
            }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    private func fotograma(_ m: Modelo) async {
        let con = dir.appendingPathComponent("pelicula_con_margen.tif"), sin = dir.appendingPathComponent("pelicula_sin_margen.tif")
        do {
            exige(try escribirPelicula(con, giro: 1, margen: true) && escribirPelicula(sin, giro: 0, margen: false), "fotograma: no se hace la película")
        } catch { return exige(false, "fotograma: \(error)") }
        await m.importar([sin, con])
        func negativo(_ nombre: String) async -> DocumentoRevelado? {
            guard let f = m.fotos.first(where: { $0.nombre == nombre }) else { exige(false, "fotograma: no se importa \(nombre)"); return nil }
            if m.seleccion != f.id { await m.seleccionar(f.id) }
            m.espacio = .darkroom
            if m.revelado == nil { m.pasarARevelado02() }
            _ = await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil }
            exige(!m.puedeRecortarAlFotograma, "fotograma: se ofrece en una foto digital")
            await finDeEvento("fotograma, \(nombre)")
            m.cambiarMaterial("negative_colour")
            _ = await esperar(tope: 10) { !m.midiendo && m.revelado?.material == "negative_colour" && m.documentoVisto == m.documento }
            await finDeEvento("fotograma, negativo")
            return m.revelado
        }
        guard let antes = await negativo("pelicula_con_margen.tif"), let w = ventanaApp, let id = m.seleccion else { return exige(false, "fotograma: sin foto") }
        exige(m.puedeRecortarAlFotograma, "fotograma: no se ofrece en un negativo")
        await capturar("97_con_margen")
        let boton = pulsar("Recortar al fotograma", en: w) { m.recortarAlFotograma() }
        exige(await esperar(tope: 10) { !m.analizandoGeometria && m.revelado != antes } != nil, "fotograma: no se recorta (aviso: \(m.aviso ?? m.avisoRecorte ?? "-"))")
        await finDeEvento("fotograma, recortada")
        let motor = try? m.sesionMotor?.recortarAlFotograma(antes)
        exige(motor?.motivo == nil && motor?.documento == m.revelado, "fotograma: no es lo que da el motor")
        exige(m.undoManager?.undoActionName == "Recortar al fotograma", "fotograma: el paso se llama \(m.undoManager?.undoActionName ?? "-")")
        if let i = m.info, let v = try? m.revelado?.vistaRecorte(ancho: i.width, alto: i.height) {
            exige(abs(abs(v.angulo) - 1) < 0.12, "fotograma: la endereza \(v.angulo)° y está torcida 1°")
            exige(v.rect[0] > 0.02 && v.rect[1] > 0.03 && v.rect[2] < 0.99 && v.rect[3] < 0.97 && v.rect[3] - v.rect[1] > 0.86, "fotograma: recorta \(v.rect)")
        } else { exige(false, "fotograma: sin recorte") }
        exige(await esperar(tope: 10) { m.documentoVisto == m.documento && m.editada != nil } != nil, "fotograma: la recortada no se ve")
        exige(await esperar(tope: 5) { (try? m.biblioteca?.documento(foto: id)) == m.documento } != nil, "fotograma: la recortada no se guarda")
        await capturar("97_recortada")

        // Otra vez: ya está, y ni un paso más.
        let recortada = m.documento
        m.recortarAlFotograma()
        exige(await esperar(tope: 10) { !m.analizandoGeometria } != nil && m.documento == recortada, "fotograma: otra vez la cambia")
        exige((m.avisoRecorte ?? "").contains("Ya está") && m.aviso == nil, "fotograma: otra vez dice «\(m.avisoRecorte ?? "-")», y el aviso «\(m.aviso ?? "-")»")
        await finDeEvento("fotograma, otra vez")
        m.undoManager?.undo()
        exige(await esperar(tope: 5) { m.revelado == antes } != nil, "fotograma: un ⌘Z no la deja como estaba")

        guard let sola = await negativo("pelicula_sin_margen.tif") else { return }
        // Por el menú, que con el inspector en otra sección sólo el aviso lo diría.
        exige(elegirEnMenus(["Foto", "Recortar al fotograma"]), "fotograma: el menú Foto no lo ofrece")
        exige(await esperar(tope: 10) { m.aviso != nil } != nil && m.aviso == m.avisoRecorte, "fotograma: por el menú, una foto sin margen no lo dice")
        exige(m.revelado == sola, "fotograma: recorta una foto sin margen")
        await capturar("97_sin_margen")
        await cerrarAviso(m)
        await finDeEvento("fotograma, aviso cerrado")
        paso("fotograma_t097", ["boton": boton, "dice": m.avisoRecorte ?? "-"])
    }
}
