import AppKit
import CedarKit
import Foundation

/// T030: las asas del recorte con el teclado, con teclas de verdad y el ratón de juez. El criterio, en `docs/PENDIENTES.md`.
extension Guion {
    private static let izq: UInt16 = 123, der: UInt16 = 124, abajo: UInt16 = 125, arriba: UInt16 = 126, esc: UInt16 = 53

    func asasConTecladoT030(_ m: Modelo, _ p3: Foto) async {
        let t0 = Date()
        m.espacio = .darkroom
        (m.comparar, m.verAntes, m.herramientaRecorte, m.proporcionRecordada) = (false, false, false, nil)
        await m.seleccionar(p3.id)
        _ = await esperar { m.editada != nil }
        guard let w = ventanaApp, m.revelado != nil, m.vistaRecorte?.intacto == true else {
            exige(false, "T030, asas: sin ventana, o la p3 no está sin recortar")
            return
        }
        w.makeKeyAndOrderFront(nil)
        _ = w.makeFirstResponder(nil)
        let antes = m.documento
        tecla("r", 15, w)
        exige(await esperar(tope: 5) { m.herramientaRecorte && self.lienzo()?.recorte != nil } != nil, "T030, asas: R no abrió la herramienta")
        exige(m.asaElegida == nil, "T030, asas: al abrir ya hay una elegida")
        var pasos = 0, comparadas = 0
        // La foto entera, con todas sus asas, cabe en el visor y con su forma (el «ajustar» de macOS redondea a enteros).
        if let l = lienzo(), let sv = l.enclosingScrollView {
            let f = l.convert(l.bounds, to: nil).size, clip = sv.contentView.frame.size
            exige(f.width <= clip.width + 0.01 && f.height <= clip.height + 0.01 && abs(f.width / f.height * l.bounds.height / l.bounds.width - 1) < 1e-6,
                  "T030, asas: la foto mide \(f) en un visor de \(clip)")
        }
        for (nombre, orden, parametros) in [("recto", "crop.set", ["rect": [0.3, 0.3, 0.62, 0.68]]), ("girado", "crop.straighten", ["angle": 12.0]),
                                            ("volteado", "photo.flipHorizontal", [:]), ("con candado", "crop.aspect", ["aspect": "toggle"])] as [(String, String, [String: Any])] {
            m.ordenRecorte(orden, parametros, nombre: nombre)
            await finDeEvento("T030, \(nombre)")
            pasos += 1
            for (asa, flecha) in [(2, Self.der), (0, Self.abajo), (4, Self.arriba), (7, Self.izq), (8, Self.abajo)] {
                await ratonYFlecha(m, w, asa: asa, tecla: flecha, "\(nombre), asa \(asa)")
                comparadas += 1
            }
        }
        await mantenidaT030(m, w)
        await sinCambioT030(m, w)
        for k in 0..<(pasos + 1) {
            undo?.undo()
            await finDeEvento("T030, asas: deshacer \(k)")
        }
        exige(m.documento == antes, "T030, asas: deshacer \(pasos + 1) pasos no devolvió el documento: alguna flecha dejó de más o de menos")
        // El candado ha dejado una proporción recordada, y con ella un recuadro: se olvida, para partir de la foto entera.
        m.proporcionRecordada = nil
        for abierta in [false, true] {
            tecla("r", 15, w)
            _ = await esperar(tope: 5) { m.herramientaRecorte == abierta && (!abierta || self.lienzo()?.recorte?.dibujo.vista.intacto == true) }
        }
        await sueltaT030(m, w)
        // Desde el recuadro sugerido (la proporción elegida en otra foto), igual que el ratón.
        m.proporcionRecordada = .medida([1.19, 1])
        tecla("r", 15, w)
        _ = await esperar(tope: 5) { !m.herramientaRecorte }
        tecla("r", 15, w)
        exige(await esperar(tope: 5) { m.herramientaRecorte && m.recorteSugerido != nil && self.lienzo()?.recorte?.dibujo.vista == m.vistaRecorte } != nil,
              "T030, asas: sin recuadro sugerido")
        await ratonYFlecha(m, w, asa: 2, tecla: Self.arriba, "recuadro sugerido")
        m.proporcionRecordada = nil
        // Sin ninguna elegida, las flechas siguen siendo la foto de al lado.
        m.elegirAsa(nil)
        let orden = m.ordenStudio, i = orden.firstIndex { $0.id == p3.id } ?? 0
        flecha(i > 0 ? Self.izq : Self.der, w)
        exige(await esperar(tope: 5) { m.seleccion != p3.id } != nil || orden.count < 2, "T030, asas: sin ninguna elegida, la flecha no cambió de foto")
        exige(!m.herramientaRecorte && m.asaElegida == nil, "T030, asas: al cambiar de foto siguen la herramienta o el asa")
        await m.seleccionar(p3.id)
        _ = await esperar { m.editada != nil }
        exige(m.documento == antes, "T030, asas: la foto no quedó como estaba")
        paso("asas_t030", ["segundos": Date().timeIntervalSince(t0), "comparadas": comparadas + 1])
    }

    /// Tab hasta `asa`, contando las pulsaciones.
    private func tabHasta(_ asa: Int, _ m: Modelo, _ w: NSWindow) {
        for _ in 0..<9 where m.asaElegida != asa { tecla("\t", 48, w) }
    }

    /// La misma asa, diez pasos: arrastrada con el ratón hasta donde la lleva la flecha, y con ⇧ y la flecha.
    private func ratonYFlecha(_ m: Modelo, _ w: NSWindow, asa: Int, tecla k: UInt16, _ donde: String) async {
        guard let l = lienzo(), let v = m.vistaRecorte else {
            exige(false, "T030, \(donde): sin lienzo o sin recorte")
            return
        }
        let doc = m.documento, tam = l.bounds.size, s = v.lugar(asa: asa)
        let p = v.pasoAsa(asa, dx: k == Self.izq ? -10 : k == Self.der ? 10 : 0, dy: k == Self.arriba ? -10 : k == Self.abajo ? 10 : 0)
        let de = CGPoint(x: s.x * tam.width, y: s.y * tam.height), a = CGPoint(x: (s.x + p.dx) * tam.width, y: (s.y + p.dy) * tam.height)
        if let e = arrastrarEnVisor([de, CGPoint(x: (de.x + a.x) / 2, y: (de.y + a.y) / 2), a]) { exige(false, "T030, \(donde): \(e)") }
        await finDeEvento("T030, ratón, \(donde)")
        let raton = m.vistaRecorte?.rect ?? [], nombre = undo?.undoActionName
        exige(m.asaElegida == asa, "T030, \(donde): arrastrar el asa \(asa) deja elegida \(String(describing: m.asaElegida))")
        exige(m.documento != doc, "T030, \(donde): el ratón no movió nada")
        undo?.undo()
        await finDeEvento("T030, deshacer el ratón, \(donde)")
        m.elegirAsa(nil)
        tabHasta(asa, m, w)
        exige(m.asaElegida == asa, "T030, \(donde): Tab no llega al asa \(asa)")
        flecha(k, w, mayus: true)
        await finDeEvento("T030, flecha, \(donde)")
        let teclado = m.vistaRecorte?.rect ?? [-1]
        exige(raton.count == teclado.count && zip(raton, teclado).allSatisfy { abs($0 - $1) < 1e-6 },
              "T030, \(donde): con la flecha \(teclado), con el ratón \(raton)")
        exige(undo?.undoActionName == nombre, "T030, \(donde): el paso se llama «\(undo?.undoActionName ?? "-")», no «\(nombre ?? "-")»")
        undo?.undo()
        await finDeEvento("T030, deshacer la flecha, \(donde)")
        exige(m.documento == doc, "T030, \(donde): un deshacer no devuelve lo de antes de la flecha")
    }

    /// Mantenerla diez veces deja lo mismo que ⇧ una, en un solo paso; mientras dura se ve el asa y el tamaño; y al soltar, el tamaño no.
    private func mantenidaT030(_ m: Modelo, _ w: NSWindow) async {
        let doc = m.documento
        m.elegirAsa(nil)
        tabHasta(2, m, w)
        flecha(Self.der, w, mayus: true)
        await finDeEvento("T030, ⇧→")
        let diez = m.vistaRecorte?.rect ?? []
        undo?.undo()
        await finDeEvento("T030, deshacer ⇧→")
        let c = "\u{F703}"
        func manda(_ tipo: NSEvent.EventType, _ repetida: Bool) {
            if let e = NSEvent.keyEvent(with: tipo, location: .zero, modifierFlags: [.numericPad, .function], timestamp: ProcessInfo.processInfo.systemUptime,
                                        windowNumber: w.windowNumber, context: nil, characters: c, charactersIgnoringModifiers: c, isARepeat: repetida, keyCode: Self.der) {
                NSApp.sendEvent(e)
            }
        }
        manda(.keyDown, false)
        for _ in 0..<9 { manda(.keyDown, true) }
        let texto = m.vistaRecorte?.textoTamano
        exige(m.letreroRecorte != nil && m.letreroRecorte == texto, "T030, mantenida: «\(m.letreroRecorte ?? "nada")», no «\(texto ?? "nada")»")
        exige(await esperar(tope: 2) { self.lienzo()?.recorte?.dibujo.asa == 2 && self.lienzo()?.recorte?.dibujo.letrero == texto } != nil,
              "T030, mantenida: el asa o el tamaño no llegaron al visor")
        await capturar("09_asa_elegida")
        manda(.keyUp, false)
        await finDeEvento("T030, mantenida")
        let r = m.vistaRecorte?.rect ?? [-1]
        exige(diez.count == r.count && zip(diez, r).allSatisfy { abs($0 - $1) < 1e-9 }, "T030: mantenida diez veces \(r), con ⇧ una \(diez)")
        exige(m.letreroRecorte == nil && m.asaElegida == 2, "T030, mantenida: al soltar queda «\(m.letreroRecorte ?? "")» y el asa \(String(describing: m.asaElegida))")
        undo?.undo()
        await finDeEvento("T030, deshacer la mantenida")
        exige(m.documento == doc, "T030: una flecha mantenida deja más de un paso de deshacer")
        // Dos pulsaciones seguidas son dos pasos.
        flecha(Self.der, w)
        await finDeEvento("T030, una")
        let una = m.documento
        flecha(Self.der, w)
        await finDeEvento("T030, dos")
        undo?.undo()
        await finDeEvento("T030, deshacer la segunda")
        exige(m.documento == una && una != doc, "T030: dos pulsaciones no son dos pasos")
        undo?.undo()
        await finDeEvento("T030, deshacer la primera")
    }

    /// Contra el borde de la foto una flecha no cambia nada, y no deja paso de deshacer.
    private func sinCambioT030(_ m: Modelo, _ w: NSWindow) async {
        m.ordenRecorte("crop.set", ["rect": [0.0, 0.0, 1.0, 1.0], "angle": 0.0], nombre: "Entera")
        await finDeEvento("T030, entera")
        let entera = m.documento
        m.elegirAsa(nil)
        for k in [Self.izq, Self.der, Self.arriba, Self.abajo] { // el recorte entero no tiene a dónde ir
            tabHasta(8, m, w)
            flecha(k, w)
        }
        await finDeEvento("T030, contra el borde")
        exige(m.documento == entera && undo?.undoActionName == "Entera", "T030: contra el borde, la flecha dejó «\(undo?.undoActionName ?? "-")»")
        await capturar("09_asa_entera")
    }

    /// Quién se queda las teclas: Esc suelta; un deslizador elegido y un asa se excluyen; ⇧Tab va al revés; con ⌘ o escribiendo, no son suyas.
    private func sueltaT030(_ m: Modelo, _ w: NSWindow) async {
        func evento(_ c: String, _ k: UInt16, _ f: NSEvent.ModifierFlags = []) -> NSEvent? {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: f, timestamp: ProcessInfo.processInfo.systemUptime,
                             windowNumber: w.windowNumber, context: nil, characters: c, charactersIgnoringModifiers: c, isARepeat: false, keyCode: k)
        }
        m.elegirAsa(nil)
        tecla("\t", 48, w)
        exige(m.asaElegida == 8, "T030: el primer Tab elige \(String(describing: m.asaElegida)), no el recorte entero")
        tecla("\t", 48, w, [.shift])
        let ultima = m.vistaRecorte?.ordenAsas.last
        exige(m.asaElegida != nil && m.asaElegida == ultima, "T030: ⇧Tab elige \(String(describing: m.asaElegida)), no \(String(describing: ultima))")
        flecha(Self.esc, w)
        exige(m.asaElegida == nil && m.herramientaRecorte, "T030: Esc no la suelta, o cierra la herramienta")
        exige(evento("\u{F703}", Self.der).map { m.teclaRecorte($0) } == false, "T030: sin ninguna elegida, la herramienta se queda la flecha")
        tecla("\t", 48, w)
        m.elegirControl(Modelo.idAngulo)
        exige(m.asaElegida == nil, "T030: elegir el deslizador del ángulo no suelta el asa")
        tecla("\t", 48, w)
        exige(m.asaElegida == 8 && m.controlElegido == nil, "T030: Tab no pasa del deslizador a las asas")
        let doc = m.documento
        exige(evento("\u{F703}", Self.der, .command).map { m.teclaRecorte($0) } == false && m.documento == doc, "T030: ⌘→ mueve el asa")
        let campo = NSTextView(frame: NSRect(x: 0, y: 0, width: 80, height: 20))
        w.contentView?.addSubview(campo)
        _ = w.makeFirstResponder(campo)
        exige(evento("\u{F703}", Self.der).map { m.teclaRecorte($0) } == false && evento("\t", 48).map { m.teclaRecorte($0) } == false && m.documento == doc,
              "T030: escribiendo en un campo, la herramienta se queda las teclas")
        _ = w.makeFirstResponder(nil)
        campo.removeFromSuperview()
        // La foto entera: su esquina se coge también desde fuera, en el fondo, y ahí el cursor lo dice.
        if let l = lienzo(), let v = m.vistaRecorte, let clip = l.enclosingScrollView?.contentView {
            let a = l.enclosingScrollView?.magnification ?? 1, esquina = v.asas(en: l.bounds.size)[0]
            // Hacia el lado en el que hay fondo, y a 8 puntos del borde de la ventana: los primeros son de macOS, para estirarla (T102).
            let hueco = clip.bounds.minY < -8 / a
            let de = CGPoint(x: esquina.x + (hueco ? 8 : -6) / a, y: esquina.y + (hueco ? -6 : 8) / a), hasta = CGPoint(x: de.x + 0.2 * l.bounds.width, y: de.y + 0.2 * l.bounds.height)
            exige(v.intacto && clip.bounds.contains(de) && !l.bounds.contains(de), "T030: la foto no está entera, o no hay fondo a su alrededor: \(clip.bounds)")
            for (tipo, p) in [(NSEvent.EventType.leftMouseDown, de), (.leftMouseDragged, hasta), (.leftMouseUp, hasta)] {
                if let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                              windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) { w.sendEvent(e) }
            }
            await finDeEvento("T030, desde fuera")
            let r = m.vistaRecorte?.rect ?? []
            exige(m.asaElegida == 0 && r.count == 4 && abs(r[0] - 0.2) < 0.01 && abs(r[1] - 0.2) < 0.01, "T030: la esquina no se coge desde fuera de la foto: \(r), asa \(String(describing: m.asaElegida))")
            exige(clip.trackingAreas.contains { $0.owner === l }, "T030: el cursor no se sigue fuera de la foto")
            if m.documento != doc {
                undo?.undo()
                await finDeEvento("T030, deshacer desde fuera")
            }
        } else { exige(false, "T030: sin lienzo") }
        m.herramientaEnderezar = true
        exige(evento("\u{F703}", Self.der).map { m.teclaRecorte($0) } == false, "T030: enderezando, la flecha mueve el asa")
        m.herramientaEnderezar = false
        m.elegirAsa(nil)
    }
}
