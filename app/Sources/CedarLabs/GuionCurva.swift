import AppKit
import CedarKit

/// La curva de puntos (T080), por la app: el ratón en la gráfica, las flechas, arrastrar sobre la foto, los pasos de deshacer y con qué
/// se quita la herramienta. Qué hace cada orden lo juzga el motor; aquí, que cada gesto pida la suya y deje un paso.
extension Guion {
    /// Dos rampas de grises de 900 × 600, de negro a blanco y al revés.
    private func escribirRampa(_ url: URL, alReves: Bool) throws -> Bool {
        let (w, h) = (900, 600)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        for y in 0..<h {
            for x in 0..<w { for c in 0..<3 { px[y * rep.bytesPerRow + x * 3 + c] = UInt8(255 * (alReves ? w - 1 - x : x) / (w - 1)) } }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    private func grafica() -> LienzoCurva? {
        var pila: [NSView] = ventanaApp?.contentView.map { [$0] } ?? []
        while let v = pila.popLast() {
            if let l = v as? LienzoCurva { return l }
            pila.append(contentsOf: v.subviews)
        }
        return nil
    }

    /// Un gesto del ratón en la gráfica, por puntos de la curva; dice por qué no pudo, si no pudo.
    private func enGrafica(_ puntos: [PuntoCurva], clics: Int = 1, flags: NSEvent.ModifierFlags = []) async -> String? {
        guard let g = grafica(), let w = g.window else { return "no hay gráfica" }
        g.scrollToVisible(g.bounds)
        // Tras moverse el panel, SwiftUI tarda en saber dónde ha quedado cada cosa: hasta entonces el clic cae en el
        // contenedor (24-dic, 38 fallos que no eran de la curva). Se espera a que la gráfica esté bajo el puntero.
        func sitios() -> [NSPoint] { puntos.map { g.convert(g.sitio($0), to: nil) } }
        func encima() -> NSView? { w.contentView?.hitTest(sitios()[0]) }
        guard await esperar(tope: 3, { encima() === g }) != nil else { return "encima de la gráfica está \(encima().map { "\(type(of: $0))" } ?? "nada")" }
        let sitios = sitios()
        for (tipo, p) in [(NSEvent.EventType.leftMouseDown, sitios[0])] + sitios.dropFirst().map({ (.leftMouseDragged, $0) }) + [(.leftMouseUp, sitios.last!)] {
            guard let e = NSEvent.mouseEvent(with: tipo, location: p, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                                             windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: clics, pressure: tipo == .leftMouseUp ? 0 : 1)
            else { return "sin evento" }
            NSApp.sendEvent(e)
        }
        return nil
    }

    func curvaT080(_ m: Modelo) async {
        guard let w = ventanaApp else { return exige(false, "curva: sin ventana") }
        let urls = ["rampa.tif", "rampa_al_reves.tif"].map { dir.appendingPathComponent($0) }
        do {
            guard try escribirRampa(urls[0], alReves: false), try escribirRampa(urls[1], alReves: true) else { return exige(false, "curva: sin fotos") }
        } catch { return exige(false, "curva: \(error)") }
        await m.importar(urls)
        guard let una = m.fotos.first(where: { $0.nombre == "rampa.tif" }), let otra = m.fotos.first(where: { $0.nombre == "rampa_al_reves.tif" }) else {
            return exige(false, "curva: no se importaron")
        }
        let (desplegadas, espacio) = (m.desplegadas, m.espacio)
        defer { (m.desplegadas, m.espacio) = (desplegadas, espacio) }
        m.espacio = .darkroom
        m.desplegadas = [Modelo.seccionCurva]
        await m.seleccionar(una.id)
        exige(await esperar(tope: 5) { m.editada != nil && m.revelado != nil && self.grafica() != nil } != nil, "curva: la gráfica no sale")
        await finDeEvento("curva, abierta")
        w.makeFirstResponder(nil)
        guard let partida = m.revelado, let g = grafica() else { return }
        let px = 1 / Double(g.cuadro.width)
        var general: [PuntoCurva] { m.puntosCurva?.puntos ?? [] }
        func cerca(_ a: PuntoCurva?, _ x: Double, _ y: Double, _ tope: Double) -> Bool { a.map { abs($0.x - x) <= tope && abs($0.y - y) <= tope } ?? false }
        /// Que el último gesto sea un paso, y que deshacerlo y rehacerlo vuelvan a los documentos exactos.
        func unPaso(_ que: String, desde antes: DocumentoRevelado?, nombre: String = "Curva") async {
            await finDeEvento("curva, \(que)")
            let despues = m.revelado
            exige(despues != antes && undo?.undoActionName == nombre, "curva, \(que): el paso es «\(undo?.undoActionName ?? "-")», y no «\(nombre)», o no cambió nada")
            undo?.undo()
            exige(m.revelado == antes, "curva, \(que): un deshacer no vuelve a lo de antes")
            await finDeEvento("curva, \(que), deshecho")
            undo?.redo()
            exige(m.revelado == despues, "curva, \(que): rehacer no lo deja igual")
            await finDeEvento("curva, \(que), rehecho")
        }

        exige(await esperar(tope: 5) { m.histogramaCurva?.cuentas.contains { $0 > 0 } == true } != nil, "curva: no llega el histograma de lo que entra")
        await capturar("80_curva_recta")

        // Un clic pone un punto donde se pulsa; arrastrarlo lo lleva; ⌥, la décima parte; pulsarlo sin moverlo no hace nada.
        var antes = m.revelado
        if let e = await enGrafica([PuntoCurva(0.25, 0.15)]) { exige(false, "curva, clic: \(e)") }
        exige(general.count == 3 && cerca(general.dropFirst().first, 0.25, 0.15, 1.5 * px) && m.puntoCurva == 1, "curva: el clic deja \(general), elegido \(m.puntoCurva.map(String.init) ?? "-")")
        await unPaso("un punto", desde: antes)
        antes = m.revelado
        let p1 = general.indices.contains(1) ? general[1] : PuntoCurva(0, 0)
        // Lejos de la diagonal: un punto justo en ella no cambia la foto, y el documento no lo guarda.
        if let e = await enGrafica([p1, PuntoCurva(p1.x + 0.05, p1.y + 0.1), PuntoCurva(p1.x + 0.1, p1.y + 0.3)]) { exige(false, "curva, arrastre: \(e)") }
        exige(general.count == 3 && cerca(general.dropFirst().first, p1.x + 0.1, p1.y + 0.3, 1.5 * px), "curva: el arrastre deja \(general)")
        await unPaso("un arrastre", desde: antes)
        // deshacer cambia los puntos, pero sigue habiendo tres: el elegido es el mismo
        antes = m.revelado
        let p2 = general.indices.contains(1) ? general[1] : PuntoCurva(0, 0)
        if let e = await enGrafica([p2, PuntoCurva(p2.x, p2.y + 0.3)], flags: .option) { exige(false, "curva, ⌥: \(e)") }
        exige(cerca(general.dropFirst().first, p2.x, p2.y + 0.03, 1.5 * px), "curva: con ⌥ deja \(general)")
        await unPaso("⌥", desde: antes)
        antes = m.revelado
        let p3 = general.indices.contains(1) ? general[1] : PuntoCurva(0, 0)
        undo?.setActionName("marca")
        if let e = await enGrafica([p3]) { exige(false, "curva, pulsar: \(e)") }
        await finDeEvento("curva, pulsar un punto")
        exige(m.revelado == antes && undo?.undoActionName == "marca", "curva: pulsar un punto sin moverlo deja un paso")
        await capturar("80_curva_puntos")

        // Las flechas: 1/255, ⇧ diez, y mantenida, un solo paso.
        antes = m.revelado
        let x0 = general[1].x
        tecla("\u{F703}", 124, w)
        exige(cerca(general[1], ((x0 * 255).rounded() + 1) / 255, general[1].y, 1e-9), "curva: → deja \(general[1].x * 255)")
        await unPaso("una flecha", desde: antes)
        antes = m.revelado
        let y0 = general[1].y
        for k in 0..<6 {
            if let e = NSEvent.keyEvent(with: k < 5 ? .keyDown : .keyUp, location: .zero, modifierFlags: [.shift], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                        context: nil, characters: "\u{F700}", charactersIgnoringModifiers: "\u{F700}", isARepeat: (1..<5).contains(k), keyCode: 126) { NSApp.sendEvent(e) }
        }
        exige(cerca(general[1], general[1].x, min(((y0 * 255).rounded() + 50) / 255, 1), 1e-9), "curva: ⇧↑ cinco veces deja \(general[1].y * 255), y partía de \(y0 * 255)")
        await unPaso("⇧↑ mantenida", desde: antes)
        // Tab da la vuelta, en los dos sentidos.
        if !NSApp.isFullKeyboardAccessEnabled {
            var visto: [Int] = []
            for f in [NSEvent.ModifierFlags](repeating: [], count: 3) + [.shift] {
                tecla("\t", 48, w, f)
                visto.append(m.puntoCurva ?? -1)
            }
            exige(visto == [2, 0, 1, 0], "curva: Tab pasa por \(visto)")
        }
        // Supr en un extremo lo devuelve a su esquina; en otro, lo quita. Esc lo suelta y las flechas vuelven a ser la foto siguiente.
        m.elegirPuntoCurva(0)
        tecla("\u{F701}", 125, w)
        tecla("\u{F700}", 126, w, [.shift])
        await finDeEvento("curva, extremo")
        exige(general[0].y > 0.03, "curva: el extremo no sube: \(general[0])")
        tecla("\u{7F}", 51, w)
        await finDeEvento("curva, Supr en el extremo")
        exige(general.count == 3 && general[0] == PuntoCurva(0, 0), "curva: Supr en un extremo deja \(general)")
        m.elegirPuntoCurva(1)
        antes = m.revelado
        tecla("\u{7F}", 51, w)
        exige(general.count == 2 && m.puntoCurva == nil && m.revelado == partida, "curva: Supr no quita el punto: \(general)")
        await unPaso("Supr", desde: antes)
        // Dos clics: en un sitio vacío, uno; en uno que ya estaba, fuera.
        for clics in [1, 2] { if let e = await enGrafica([PuntoCurva(0.6, 0.8)], clics: clics) { exige(false, "curva, dos clics: \(e)") } }
        await finDeEvento("curva, dos clics en vacío")
        exige(general.count == 3, "curva: dos clics en un sitio vacío dejan \(general)")
        for clics in [1, 2] { if let e = await enGrafica([PuntoCurva(0.6, 0.8)], clics: clics) { exige(false, "curva, dos clics: \(e)") } }
        await finDeEvento("curva, dos clics en un punto")
        exige(general.count == 2 && m.revelado == partida, "curva: dos clics en un punto dejan \(general)")

        // Uno puesto en la misma diagonal no cambia la foto, y sigue ahí para moverlo.
        m.empezarCurva(en: PuntoCurva(0.5, 0.5), lado: 200, clics: 1)
        m.terminarCurva()
        exige(general.count == 3 && m.puntoCurva == 1 && m.revelado == partida, "curva: un punto en la diagonal deja \(general)")
        tecla("\u{F700}", 126, w, [.shift])
        exige(general.count == 3 && general[1].y > 0.53, "curva: y no se puede mover: \(general)")
        await finDeEvento("curva, desde la diagonal")
        tecla("\u{1b}", 53, w)
        exige(m.puntoCurva == nil, "curva: Esc no suelta el punto")
        undo?.undo()
        await finDeEvento("curva, deshacer la diagonal")
        tecla("\u{F703}", 124, w)
        if m.ordenStudio.last?.id != una.id {
            exige(await esperar(tope: 5) { m.seleccion != una.id } != nil, "curva: sin punto elegido, → no pasa a la foto siguiente")
        }
        await m.seleccionar(una.id)
        _ = await esperar(tope: 5) { m.editada != nil && m.revelado == partida }

        // Un canal: el suyo y no los demás; el histograma es el suyo.
        m.canalCurva = .azul
        exige(await esperar(tope: 5) { m.histogramaCurva?.canal == .azul } != nil, "curva: el histograma no es el del azul")
        antes = m.revelado
        if let e = await enGrafica([PuntoCurva(0.5, 0.7)]) { exige(false, "curva, azul: \(e)") }
        let v = try? m.revelado?.vistaCurva()
        exige(v?.canal(.azul)?.puntos.count == 3 && v?.canal(.general)?.puntos.count == 2, "curva: el azul no se pone, o toca la general")
        await unPaso("el azul", desde: antes, nombre: "Curva del azul")
        await capturar("80_curva_azul")
        m.enderezarCurva()
        await finDeEvento("curva, quitar el azul")
        exige(m.revelado == partida, "curva: quitar la del azul no deja la foto como estaba")
        m.canalCurva = .general

        // Las hechas, y las de los presets propios, a la vista.
        antes = m.revelado
        m.curvaHecha(.fuerte)
        let enElMenu = await esperar(tope: 3) { self.menu(CurvaHecha.fuerte.nombre) }
        exige(general.count == 5 && enElMenu != nil, "curva: la hecha deja \(general), y el menú \(enElMenu == nil ? "no la nombra" : "la nombra")")
        await unPaso("la hecha", desde: antes, nombre: "Curva: contraste fuerte")
        m.aplicarPreset("cl.eggers")
        await finDeEvento("curva, Eggers")
        exige(general.count > 2, "curva: la del preset Eggers no se ve: \(general)")
        await capturar("80_curva_eggers")
        m.curvaHecha(.recta)
        await finDeEvento("curva, recta")
        exige(general.count == 2, "curva: la recta deja \(general)")
        m.confirmar(.proceso2(partida), desde: m.documento, nombre: "Partida")
        await finDeEvento("curva, partida")

        await desdeLaFoto(m, w, partida)
        m.ajusteEnFoto = nil
        m.canalCurva = .general

        // Un negativo en blanco y negro: sólo la general.
        if let s = m.sesionMotor, let n = try? s.medirNegativo(try partida.conMaterial("negative_bw")) {
            m.canalCurva = .rojo
            m.confirmar(.proceso2(n), desde: m.documento, nombre: "Material")
            await finDeEvento("curva, negativo")
            exige(m.vistaCurva?.ofrecidos == [.general] && m.canalCurva == .general, "curva: en un negativo en blanco y negro se ofrecen \(m.vistaCurva?.ofrecidos ?? [])")
            await capturar("80_curva_bn")
            undo?.undo()
            await finDeEvento("curva, fuera el negativo")
        } else { exige(false, "curva: no se pudo medir el negativo de prueba") }
        exige(m.revelado == partida && m.aviso == nil, "curva: al acabar no queda como empezó, o hay un aviso: \(m.aviso ?? "-")")
        await miniaturasAlDia("curva", m, solo: [una.id, otra.id])
        paso("curva_t080", ["lado_de_la_grafica": Double(g.cuadro.width)])
    }

    /// Con la herramienta en la mano: lo que hay debajo se aclara al subir, también si se suelta antes de saber qué había.
    private func desdeLaFoto(_ m: Modelo, _ w: NSWindow, _ partida: DocumentoRevelado) async {
        if !pulsar("Desde la foto", en: w, si: { m.ajusteEnFoto = .curva }) { paso("curva_boton_por_el_modelo") }
        exige(await esperar(tope: 2) { m.ajusteEnFoto == .curva && self.lienzo()?.tono != nil } != nil, "curva, foto: la herramienta no se coge")
        guard let l = lienzo() else { return exige(false, "curva, foto: sin lienzo") }
        func en(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x * l.bounds.width, y: y * l.bounds.height) }
        let a = Double(l.enclosingScrollView?.magnification ?? 1)
        func gris(_ x: Double) -> Int? {
            guard let img = m.editada, let d = bytes(img) else { return nil }
            return Int(d[img.height / 2 * img.bytesPerRow + Int(x * Double(img.width)) * 4 + 1])
        }
        let antes = gris(0.4)
        await capturar("80_curva_desde_la_foto")
        // sin arrastrar, nada
        if let e = arrastrarEnVisor([en(0.4, 0.5), en(0.4, 0.5)], porLaApp: true) { exige(false, "curva, foto: \(e)") }
        _ = await esperar(tope: 3) { m.gestoEnFoto == nil }
        exige(m.revelado == partida && m.gestoEnFoto == nil, "curva, foto: un clic sin arrastrar cambia algo")
        await finDeEvento("curva, foto, clic")
        // 40 puntos de pantalla hacia arriba, de un tirón: se suelta antes de que el motor diga qué había debajo
        if let e = arrastrarEnVisor([en(0.4, 0.5), CGPoint(x: en(0.4, 0).x, y: en(0, 0.5).y - 20 / a), CGPoint(x: en(0.4, 0).x, y: en(0, 0.5).y - 40 / a)], porLaApp: true) {
            exige(false, "curva, foto: \(e)")
        }
        exige(await esperar(tope: 5) { m.gestoEnFoto == nil && m.revelado != partida } != nil, "curva, foto: el arrastre no deja nada")
        let p = m.puntosCurva?.puntos ?? []
        exige(p.count == 3 && abs(p[1].x - 0.4) < 2.5 / 255 && abs(p[1].y - p[1].x - 40.0 / 255) < 1.0 / 255, "curva, foto: arrastrar 40 hacia arriba en 0,4 deja \(p)")
        await finDeEvento("curva, foto, arrastre")
        exige(undo?.undoActionName == "Curva" && m.puntoCurva == 1, "curva, foto: el paso es «\(undo?.undoActionName ?? "-")», el elegido \(m.puntoCurva.map(String.init) ?? "-")")
        exige(await esperar(tope: 5) { (gris(0.4) ?? 0) > (antes ?? 255) + 25 } != nil, "curva, foto: el tono de debajo pasa de \(antes ?? -1) a \(gris(0.4) ?? -1)")
        await capturar("80_curva_tras_la_foto")
        // otra vez en el mismo tono, hacia abajo: mueve el que ya está
        if let e = arrastrarEnVisor([en(0.4, 0.4), CGPoint(x: en(0.4, 0).x, y: en(0, 0.4).y + 40 / a)], porLaApp: true) { exige(false, "curva, foto: \(e)") }
        _ = await esperar(tope: 5) { m.gestoEnFoto == nil }
        exige((m.puntosCurva?.puntos.count ?? 0) <= 3 && abs((m.puntosCurva?.puntos.dropFirst().first?.y ?? 0) - 0.4) < 3.0 / 255, "curva, foto: bajar lo subido deja \(m.puntosCurva?.puntos ?? [])")
        await finDeEvento("curva, foto, vuelta")
        // Esc suelta el punto y después la herramienta; las del visor se quitan unas a otras
        if m.puntoCurva != nil { tecla("\u{1b}", 53, w) }
        exige(m.puntoCurva == nil && m.ajusteEnFoto == .curva, "curva, foto: el primer Esc suelta la herramienta")
        tecla("\u{1b}", 53, w)
        exige(m.ajusteEnFoto == nil, "curva, foto: el segundo Esc no la suelta")
        for (nombre, abre, cierra) in [("el cuentagotas", { m.cuentagotas = .balance }, { m.cuentagotas = nil }), ("el recorte", { m.herramientaRecorte = true }, { m.herramientaRecorte = false }),
                                       ("retocar", { m.herramientaRetocar = true }, { m.herramientaRetocar = false }), ("las líneas", { m.herramientaLineas = true }, { m.herramientaLineas = false }),
                                       ("una máscara", { m.dibujarMascara("linear") }, { m.dibujarMascara(nil) }), ("el antes", { m.verAntes = true }, { m.verAntes = false })] as [(String, () -> Void, () -> Void)] {
            m.ajusteEnFoto = .curva
            abre()
            exige(m.ajusteEnFoto == nil, "curva, foto: \(nombre) la deja en la mano")
            m.ajusteEnFoto = .curva
            exige(m.cuentagotas == nil && !m.herramientaRecorte && !m.herramientaRetocar && !m.herramientaLineas && m.dibujandoMascara == nil && !m.verAntes, "curva, foto: no quita \(nombre)")
            cierra()
            await finDeEvento("curva, foto, \(nombre)")
        }
        m.desplegadas = [Modelo.seccionCurva]
        m.ajusteEnFoto = .curva
        m.desplegadas = []
        exige(m.ajusteEnFoto == nil && m.vistaCurva == nil, "curva, foto: cerrar la sección la deja en la mano")
        m.desplegadas = [Modelo.seccionCurva]
        m.confirmar(.proceso2(partida), desde: m.documento, nombre: "Partida")
        await finDeEvento("curva, foto, partida")
    }
}
