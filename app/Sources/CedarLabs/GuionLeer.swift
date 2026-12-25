import AppKit
import CedarKit

/// Leer la foto (T086), por la app: el puntero de verdad (los eventos que recibe la zona del lienzo), lo que cambia al mover un ajuste,
/// los tres medidores con su control, la densidad de un negativo y los datos de la toma.
extension Guion {
    func leerT086(_ m: Modelo) async {
        guard let dir = ficheros.first?.deletingLastPathComponent() else { return exige(false, "leer: sin originales") }
        func abre(_ nombre: String, _ url: URL) async -> Bool {
            await m.importar([url])
            guard let f = m.fotos.first(where: { $0.nombre == nombre }) else { return false }
            if m.seleccion != f.id { await m.seleccionar(f.id) }
            m.espacio = .darkroom
            if m.revelado == nil { m.pasarARevelado02() }
            m.zoom(.ajustar)
            // Y el lienzo: SwiftUI lo monta en una pasada posterior a la de la vista (como en G4).
            return await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento && (self.lienzo()?.bounds.width ?? 0) > 1 } != nil
        }
        // Un lienzo nuevo sigue al puntero en cuanto está en la ventana, sin esperar a que AppKit lo avise (T106).
        let nuevo = LienzoVisor(frame: NSRect(x: 0, y: 0, width: 8, height: 8))
        ventanaApp?.contentView?.addSubview(nuevo)
        exige(nuevo.window != nil && nuevo.trackingAreas.contains { $0.owner === nuevo.seguidor }, "leer: un lienzo nuevo no sigue al puntero")
        nuevo.removeFromSuperview()
        // El ratón de verdad puede estar parado encima de la ventana, y al recolocarse algo AppKit dice dónde está: la app lee ahí, que es lo
        // suyo, y no donde lo pone el guion. Mientras dura, el lienzo no lo oye.
        var sinRaton: [(NSView, NSTrackingArea)] = []
        defer { for (v, z) in sinRaton { v.addTrackingArea(z) } }
        /// Lleva el puntero a un punto de la foto, por el evento que manda AppKit; `nil`, fuera.
        func puntero(_ x: Double?, _ y: Double = 0.5) {
            guard let l = lienzo(), let w = ventanaApp else { return exige(false, "leer: sin lienzo") }
            if !sinRaton.contains(where: { $0.0 === l }) {
                let suya = l.trackingAreas.first { $0.owner === l.seguidor }
                exige(suya?.options.contains(.mouseMoved) == true, "leer: el lienzo no sigue al puntero")
                if let suya {
                    l.removeTrackingArea(suya)
                    sinRaton.append((l, suya))
                }
            }
            let en = l.convert(NSPoint(x: (x ?? 0.5) * l.bounds.width, y: y * l.bounds.height), to: nil)
            guard let e = NSEvent.mouseEvent(with: .mouseMoved, location: en, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                             windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0) else { return }
            if x == nil { l.seguidor.mouseExited(with: e) } else { l.seguidor.mouseMoved(with: e) }
        }
        func exposicion(_ v: Double) {
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { return exige(false, "leer: sin exposición") }
            let anterior = m.documento
            m.previsualizar(c, enseñado: v)
            m.confirmar(c, desde: anterior)
        }
        func valores() -> LecturaPunto? { if case let .valores(v, _)? = m.lectura { v } else { nil } }
        func nota() -> String? { if case let .nota(t)? = m.lectura { t } else { nil } }
        func medidor(_ cual: Medidor) async {
            let control = { self.controles().compactMap { $0 as? NSSegmentedControl }.first { s in (0..<s.segmentCount).contains { s.label(forSegment: $0) == cual.nombre } } }
            _ = await esperar(tope: 3) { control() != nil }
            guard let s = control(), let i = (0..<s.segmentCount).first(where: { s.label(forSegment: $0) == cual.nombre }) else { return exige(false, "leer: no hay control para «\(cual.nombre)»") }
            s.selectedSegment = i
            s.sendAction(s.action, to: s.target)
            exige(await esperar(tope: 5) { m.medidor == cual && (cual == .onda || cual == .vectorscopio) == (m.dibujoMedidor != nil) && (cual == .lab) == (m.histogramaLab != nil) } != nil, "leer: «\(cual.nombre)» no se pone")
        }
        defer { (m.medidor, m.comparar, m.marcaRecorte) = (.histograma, false, false) }

        guard await abre("srgb_q90.jpg", dir.appendingPathComponent("srgb_q90.jpg")) else { return exige(false, "leer: no se abre la foto") }
        puntero(0.4, 0.6)
        // Se espera a lo de este punto: si el ratón de verdad está encima de la ventana, al abrirse la foto ya había una lectura, la suya.
        let ahi = try? m.sesionMotor?.leer(m.documento, x: 0.4, y: 0.6)
        exige(await esperar(tope: 5) { valores() == ahi && ahi != nil } != nil, "leer: lo que enseña (\(String(describing: m.lectura))) no es lo que da el motor ahí")
        let antes = valores()
        // Con el puntero quieto, un ajuste cambia lo que hay debajo.
        exposicion(1.2)
        exige(await esperar(tope: 5) { valores() != nil && valores() != antes && m.documentoVisto == m.documento } != nil, "leer: al subir la exposición sigue diciendo \(antes?.rgb ?? "-")")
        exige((valores()?.punto.lab[0] ?? 0) > (antes?.punto.lab[0] ?? 100), "leer: con más exposición no sube la luz")

        await medidor(.onda)
        let onda = bytes(m.dibujoMedidor)
        await capturar("85_leer_onda")
        exposicion(-0.8)
        exige(await esperar(tope: 5) { m.dibujoMedidor != nil && bytes(m.dibujoMedidor) != onda } != nil, "leer: la forma de onda no cambia con la foto")
        await medidor(.vectorscopio)
        await capturar("85_leer_vectorscopio")

        // El de L*a*b* (T095): el de este documento, y cambia con la foto.
        /// Los píxeles del rosa con que acaba la franja a*, a la derecha del visor.
        func rosas() -> Int {
            guard let v = ventanaApp?.contentView, let l = lienzo()?.enclosingScrollView, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return -1 }
            v.cacheDisplay(in: v.bounds, to: rep)
            let k = Double(rep.pixelsWide) / v.bounds.width, desde = Int(l.convert(l.bounds, to: v).maxX * k) + 4
            var n = 0
            for y in 0..<(rep.pixelsHigh / 2) { for x in stride(from: desde, to: rep.pixelsWide, by: 2) {
                if let c = rep.colorAt(x: x, y: y), c.redComponent > 0.6, c.greenComponent < 0.55, c.blueComponent > 0.4, c.blueComponent < 0.8, c.redComponent > c.blueComponent + 0.1 { n += 1 }
            } }
            return n
        }
        let sinLab = rosas()
        await medidor(.lab)
        exige(m.histogramaLab == (try? m.sesionMotor?.histogramaLab(de: m.documento)), "leer: el histograma en L*a*b* no es el de esta foto")
        // Los de más, no cuántos: el vectorscopio también tiene rosa, y en la ventana de verdad son 417 (a ciegas, menos de 400).
        exige(await esperar(tope: 6) { rosas() > sinLab + 800 } != nil && sinLab >= 0, "leer: la franja a* no se ve (\(rosas()) píxeles rosas, y con el otro medidor \(sinLab))")
        await capturar("85_leer_lab")
        let lab = m.histogramaLab
        exposicion(0.6)
        exige(await esperar(tope: 5) { m.histogramaLab != nil && m.histogramaLab != lab && m.documentoVisto == m.documento } != nil, "leer: el histograma en L*a*b* no cambia con la foto")
        await medidor(.vectorscopio)  // y al pasar a otro se suelta: `medidor` lo comprueba

        puntero(nil)
        exige(m.lectura == nil, "leer: fuera de la foto sigue leyendo")
        // Lado a lado, la mitad de «Antes» es otro revelado.
        m.comparar = true
        _ = await esperar(tope: 5) { m.original != nil }
        puntero(m.division / 2)
        try? await Task.sleep(for: .milliseconds(150))
        exige(m.lectura == nil, "leer: lee el revelado sobre el «antes»")
        puntero(m.division + (1 - m.division) / 2)
        exige(await esperar(tope: 5) { valores() != nil } != nil, "leer: no lee la mitad de «Después»")
        m.comparar = false
        // Con las marcas puestas, lo dice; y al quitarlas, lee sin mover el puntero.
        m.marcaRecorte = true
        exige(await esperar(tope: 5) { nota()?.contains("marcas") == true } != nil, "leer: con el recorte marcado dice \(String(describing: m.lectura))")
        m.marcaRecorte = false
        exige(await esperar(tope: 5) { valores() != nil } != nil, "leer: al quitar las marcas no vuelve a leer")
        await medidor(.histograma)

        // Los datos de la toma, en «Fichero».
        if await abre("meta_camara.jpg", dir.appendingPathComponent("meta_camara.jpg")) {
            exige(m.toma?.camara == "Nikon FM2" && m.toma?.ubicacion == true, "leer: los datos de la toma: \(String(describing: m.toma))")
        } else { exige(false, "leer: no se abre la foto con datos") }

        // Un negativo con su borde sin exponer: ahí no hay imagen, dentro sí, y no depende de los ajustes.
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("cedar_densidad_\(UUID().uuidString.prefix(8)).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        guard (try? escribirNegativoConBorde(url)) == true, await abre(url.lastPathComponent, url) else { return exige(false, "leer: sin negativo") }
        exige(m.toma?.camara == nil, "leer: los datos son los de la foto de antes")
        m.cambiarMaterial("negative_colour")
        exige(await esperar(tope: 10) { m.revelado?.material == "negative_colour" && !m.midiendo && m.documentoVisto == m.documento } != nil, "leer: el negativo no se mide")
        puntero(0.5, 0.5)
        exige(await esperar(tope: 5) { valores()?.densidad?.sinImagen == false } != nil, "leer: la densidad dentro es \(String(describing: valores()?.densidad))")
        let densidad = valores()?.densidad
        await capturar("85_leer_densidad")
        let valor = valores()?.punto
        exposicion(1)
        exige(await esperar(tope: 5) { valores() != nil && valores()?.punto != valor } != nil, "leer: la exposición no mueve el positivo")
        exige(valores()?.densidad == densidad, "leer: la densidad cambia con la exposición: \(String(describing: valores()?.densidad)) y era \(String(describing: densidad))")
        puntero(0.5, 0.03)
        exige(await esperar(tope: 5) { valores()?.densidad?.sinImagen == true } != nil, "leer: en el borde sin exponer dice \(String(describing: valores()?.densidad))")
        puntero(nil)
        paso("leer_t086")
    }
}
