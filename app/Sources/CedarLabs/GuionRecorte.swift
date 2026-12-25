import AppKit
import CedarKit
import Foundation

/// El ensayo de la herramienta de recorte (I13.5, G3), aparte de `Guion.swift`: cada función `async` grande se parte en
/// corrutinas al compilar (`CoroSplitPass` de LLVM), y en un mismo fichero el coste crece más que linealmente (medido el
/// 19-dic: con este ensayo dentro, `Guion.swift` pasaba de 17 min; la pila, en `LazyCallGraph` de `CoroSplit`).
extension Guion {
    /// Un arrastre de verdad en el visor: pulsar en el primer punto, arrastrar por los demás y soltar en el último, en
    /// coordenadas del lienzo; los eventos van a la ventana, que los entrega a la vista de debajo. Si no puede, dice por qué.
    func arrastrarEnVisor(_ puntos: [CGPoint], flags: NSEvent.ModifierFlags = [], porLaApp: Bool = false) -> String? {
        guard let w = ventanaApp, let l = lienzo(), puntos.count >= 2 else { return "sin ventana o sin lienzo" }
        if let fuera = puntos.first(where: { !l.visibleRect.contains($0) }) { return "\(fuera) fuera de lo visible \(l.visibleRect)" }
        if let encima = w.contentView?.hitTest(l.convert(puntos[0], to: nil)), encima !== l {
            return "encima del lienzo, en \(puntos[0]), está \(type(of: encima))"
        }
        var eventos: [(NSEvent.EventType, CGPoint)] = [(.leftMouseDown, puntos[0])]
        for p in puntos.dropFirst() { eventos.append((.leftMouseDragged, p)) }
        eventos.append((.leftMouseUp, puntos[puntos.count - 1]))
        for (tipo, p) in eventos {
            guard let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: flags,
                                             timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                             context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1)
            else { return "sin evento" }
            // Por la aplicación pasa además por quien vigila los clics (`vigilarClics`); por la ventana, no.
            if porLaApp { NSApp.sendEvent(e) } else { w.sendEvent(e) }
        }
        return nil
    }

    /// I13.5, G3 (DT046): la herramienta de recorte, conducida como la persona. R la abre y la vista pasa a la foto entera;
    /// arrastrar una esquina, un lado, mover el recorte y girarlo desde fuera, con eventos del ratón de verdad: cada gesto deja
    /// lo mismo que la orden de Lightcraft que le corresponde (calculada aquí aparte, con CedarKit, desde los puntos del
    /// arrastre) y es un paso de deshacer con su nombre. O, ⇧O, A, X, ⌘] y ⌘[ por sus teclas; Intro la cierra y la vista
    /// vuelve al recorte; la miniatura, el antes y después y la exportación siguen al recorte. Al acabar, se deshace todo.
    func herramientaRecorte(_ m: Modelo, _ p3: Foto) async {
        let tg = Date()
        guard let (ancho, alto, antes) = await abrirG3(m, p3) else { return }
        var pasos = 1
        var resultados: [String] = []
        // Sin lienzo, los gestos no se hacen: que lo diga (antes se saltaban en silencio y sólo lo notaba otra comprobación).
        let lienzoG3 = lienzo()
        exige(lienzoG3 != nil, "G3: sin el lienzo del visor")
        if let l = lienzoG3 {
            for k in 0..<4 {
                guard let g = planG3(m, k, l.bounds.size, ancho, alto) else { break }
                if let e = arrastrarEnVisor(g.puntos) {
                    exige(false, "G3, gesto \(k): \(e)")
                    break
                }
                await finDeEvento("gesto de recorte \(k)")
                pasos += 1
                resultados.append(comprobarG3(m, k, g))
            }
        }
        let anguloFinal: Double = m.vistaRecorte?.angulo ?? .nan
        exige(anguloFinal == -20, "G3: girar 20° en el sentido de las agujas dejó \(anguloFinal)°, no −20°")
        await capturar("09_recorte")
        await letrerosT030(m)
        pasos += await teclasG3(m)
        let exportada = await cerrarG3(m)
        await deshacerG3(m, pasos: pasos, antes: antes)
        await proporcionRecordadaT030(m)
        await asasConTecladoT030(m, p3)
        paso("recorte_g3", ["segundos": Date().timeIntervalSince(tg), "gestos": resultados, "pasos": pasos, "exportada": exportada])
    }

    /// T030: a mitad de arrastrar una esquina se lee el tamaño junto al puntero, y a mitad de girar, el ángulo; al soltar, nada.
    /// El cursor, sin pulsar: la mano dentro del recorte y la cruz con ⌘. Deshace sus dos pasos.
    private func letrerosT030(_ m: Modelo) async {
        guard let w = ventanaApp, let l = lienzo(), let v = m.vistaRecorte else {
            exige(false, "T030: sin ventana, sin lienzo o sin recorte")
            return
        }
        let antes = m.documento, tam = l.bounds.size, c = v.centro(en: tam), asa = v.asas(en: tam)[2]
        func raton(_ tipo: NSEvent.EventType, _ p: CGPoint, _ flags: NSEvent.ModifierFlags = []) -> NSEvent? {
            NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1)
        }
        for (flags, cursor, nombre) in [([], NSCursor.openHand, "la mano"), (.command, .crosshair, "la cruz")] as [(NSEvent.ModifierFlags, NSCursor, String)] {
            if let e = raton(.mouseMoved, c, flags) { l.mouseMoved(with: e) }
            exige(NSCursor.current == cursor, "T030: dentro del recorte el cursor no es \(nombre)")
        }
        // Hacia dentro y poco, para no salirse de la foto; girar, desde encima del recorte.
        let fuera = CGPoint(x: c.x, y: max(v.esquinas(en: tam).map(\.y).min() ?? 0, 0) / 2)
        for (nombre, de, a) in [("tamano", asa, CGPoint(x: asa.x + (c.x - asa.x) * 0.2, y: asa.y + (c.y - asa.y) * 0.2)),
                                ("angulo", fuera, CGPoint(x: fuera.x + 0.06 * tam.width, y: fuera.y))] {
            if let e = raton(.leftMouseDown, de) { w.sendEvent(e) }
            exige(m.letreroRecorte == nil, "T030, \(nombre): hay letrero antes de arrastrar")
            for f in [0.5, 1.0] {
                if let e = raton(.leftMouseDragged, CGPoint(x: de.x + (a.x - de.x) * f, y: de.y + (a.y - de.y) * f)) { w.sendEvent(e) }
            }
            let esperado = nombre == "tamano" ? m.vistaRecorte?.textoTamano : m.vistaRecorte.map { GiroRecorte.texto($0.angulo) }
            exige(m.letreroRecorte != nil && m.letreroRecorte == esperado, "T030, \(nombre): «\(m.letreroRecorte ?? "nada")», no «\(esperado ?? "nada")»")
            exige(await esperar(tope: 3) { l.recorte?.dibujo.letrero == esperado } != nil, "T030, \(nombre): el letrero no llegó al visor")
            exige(l.punteroRecorte == a || hypot((l.punteroRecorte?.x ?? -9) - a.x, (l.punteroRecorte?.y ?? -9) - a.y) < 1, "T030, \(nombre): el letrero no está junto al puntero")
            await capturar("09_letrero_\(nombre)")
            if let e = raton(.leftMouseUp, a) { w.sendEvent(e) }
            await finDeEvento("letrero \(nombre)")
            exige(m.letreroRecorte == nil && l.punteroRecorte == nil, "T030, \(nombre): el letrero sigue después de soltar")
        }
        for k in 0..<2 {
            undo?.undo()
            await finDeEvento("deshacer T030 \(k)")
        }
        exige(m.documento == antes, "T030: deshacer los dos arrastres no devolvió el documento de antes")
    }

    /// T030 (DT093): la proporción elegida en una foto espera como recuadro en la siguiente sin recortar. Se ve sin tocar el
    /// documento; el primer arrastre parte de ella y es un paso; Intro la aplica; R cierra sin aplicarla; «Restablecer» la olvida.
    private func proporcionRecordadaT030(_ m: Modelo) async {
        guard let w = ventanaApp, let r = m.revelado, let i = m.info else {
            exige(false, "DT093: sin ventana o sin revelado")
            return
        }
        let antes = m.documento
        exige(m.vistaRecorte?.intacto == true && !m.herramientaRecorte, "DT093: la foto de partida ya está recortada o la herramienta, abierta")
        m.proporcionRecordada = nil
        m.ordenRecorte("crop.aspect", ["aspect": "1.19x1"], nombre: "Proporción")
        await finDeEvento("DT093, elegir")
        undo?.undo()
        await finDeEvento("DT093, deshacer")
        let esperado = try? r.sugiriendo(.medida([1.19, 1]), ancho: i.width, alto: i.height)?.vistaRecorte(ancho: i.width, alto: i.height)
        exige(m.documento == antes && m.vistaRecorte?.intacto == true, "DT093: con la herramienta cerrada, la foto no sale entera")
        // Abrir: el recuadro se ve y el documento no cambia; R la cierra sin aplicarlo.
        tecla("r", 15, w)
        exige(await esperar(tope: 5) { m.herramientaRecorte && self.lienzo()?.recorte?.dibujo.vista == esperado } != nil && esperado != nil,
              "DT093: al abrir, el recuadro es \(Guion.describir(m.vistaRecorte)), no \(Guion.describir(esperado))")
        exige(m.documento == antes, "DT093: abrir la herramienta cambió el documento")
        await capturar("09_proporcion_recordada")
        // La foto entera cabe en el visor (en la primera captura asomaba la barra de desplazamiento).
        let l0 = lienzo(), sv0 = l0?.enclosingScrollView
        let ancha = (l0?.frame.width ?? 0) * (sv0?.magnification ?? 0), clip = sv0?.contentView.frame.width ?? -1
        exige(ancha <= clip + 0.5, "DT093: la foto mide \(ancha) de ancho en pantalla y el visor \(clip)")
        tecla("r", 15, w)
        exige(await esperar(tope: 5) { !m.herramientaRecorte } != nil && m.documento == antes, "DT093: cerrar con R aplicó el recuadro")
        // El primer arrastre parte del recuadro: el resultado es el de Lightcraft desde él, con su proporción, en un paso.
        tecla("r", 15, w)
        _ = await esperar(tope: 5) { self.lienzo()?.recorte?.dibujo.vista == esperado }
        if let l = lienzo(), let v = m.vistaRecorte, let base = m.recorteSugerido {
            let de = v.asas(en: l.bounds.size)[2], a = CGPoint(x: de.x - 0.2 * l.bounds.width, y: de.y - 0.2 * l.bounds.height), puntos = Guion.trayecto(de, a)
            let dara = Guion.arrastreLightcraft(base, v, asa: 2, puntos, tam: l.bounds.size, ancho: i.width, alto: i.height)
            if let e = arrastrarEnVisor(puntos) { exige(false, "DT093: \(e)") }
            await finDeEvento("DT093, arrastrar")
            let q = m.vistaRecorte?.recortado ?? [0, 1]
            exige(dara != nil && m.vistaRecorte.map { Guion.casi($0.rect, dara!.rect) } == true, "DT093: el arrastre dejó \(Guion.describir(m.vistaRecorte)), no \(Guion.describir(dara))")
            exige(abs(q[0] / q[1] - 1.19) < 0.01 && m.documento != antes, "DT093: el recorte arrastrado mide \(q)")
            undo?.undo()
            await finDeEvento("DT093, deshacer el arrastre")
            exige(m.documento == antes && m.recorteSugerido != nil, "DT093: un deshacer no devuelve la foto sin recortar con su recuadro")
        } else { exige(false, "DT093: sin recuadro del que arrastrar") }
        // Intro lo aplica y cierra.
        tecla("\r", 36, w)
        exige(await esperar(tope: 5) { !m.herramientaRecorte } != nil && m.vistaRecorte == esperado && m.documento != antes, "DT093: Intro no dejó el recuadro")
        await finDeEvento("DT093, Intro")
        undo?.undo()
        await finDeEvento("DT093, deshacer Intro")
        // Quitar el candado o restablecer la olvidan sin tocar la foto.
        for (nombre, orden, p) in [("candado", "crop.aspect", ["aspect": "toggle"]), ("restablecer", "crop.reset", [:])] as [(String, String, [String: Any])] {
            m.proporcionRecordada = .medida([1.19, 1])
            m.herramientaRecorte = true
            exige(m.recorteSugerido != nil, "DT093, \(nombre): no hay recuadro")
            m.ordenRecorte(orden, p, nombre: nombre)
            exige(m.proporcionRecordada == nil && m.recorteSugerido == nil && m.documento == antes, "DT093, \(nombre): no la olvida o toca la foto")
            m.recorteHecho()
            exige(m.documento == antes, "DT093, \(nombre): Intro recorta después")
        }
        exige(m.documento == antes, "DT093: el documento no quedó como estaba")
        paso("proporcion_recordada_dt093", ["recuadro": Guion.describir(esperado), "foto_en_pantalla": ancha, "visor": clip])
    }

    /// Un gesto planeado: su nombre de deshacer, los puntos del arrastre en el lienzo y lo que tiene que dejar según
    /// Lightcraft, calculado aparte desde el documento de antes del gesto y el recorte que tenía.
    struct GestoG3 {
        let nombre: String
        let puntos: [CGPoint]
        let esperado: VistaRecorte?
        let rectAntes: [Double]
        let anguloAntes: Double
    }

    /// Abre la p3 en Darkroom, le pone un recorte de partida (para que las asas no caigan en el borde del lienzo; un paso) y
    /// abre la herramienta con R: la vista pasa a la foto entera. Devuelve el tamaño del original y el documento de antes.
    private func abrirG3(_ m: Modelo, _ p3: Foto) async -> (Int, Int, Documento)? {
        m.espacio = .darkroom
        m.comparar = false
        m.verAntes = false
        await m.seleccionar(p3.id)
        _ = await esperar { m.editada != nil }
        guard let w = ventanaApp, let info = m.info, m.revelado != nil else {
            exige(false, "G3: sin ventana o la p3 no es de 0.2")
            return nil
        }
        let antes = m.documento
        w.makeKeyAndOrderFront(nil)
        _ = w.makeFirstResponder(nil)
        m.ordenRecorte("crop.set", ["rect": [0.2, 0.15, 0.8, 0.85]], nombre: "Recorte")
        await finDeEvento("crop.set")
        // Antes de abrir, la vista tiene que ser ya el recorte (otra forma que la foto entera): si no, la imagen vieja, sin
        // recortar, pasaría por la vista de la herramienta mientras llega el revelado nuevo (lo destapó un mutante que
        // revelaba recortado con la herramienta abierta y sobrevivía según cuándo llegara el revelado).
        let formaAntes: Double = m.vistaRecorte.map { $0.recortado[0] / $0.recortado[1] } ?? -1
        let recortada = await esperar { abs(Guion.forma(m.editada) - formaAntes) < 0.02 } != nil
        exige(recortada && abs(formaAntes - Double(info.width) / Double(info.height)) > 0.1,
              "antes de abrir la herramienta, la vista no es el recorte: \(Guion.forma(m.editada)) frente a \(formaAntes)")
        tecla("r", 15, w)
        let abierta = await esperar(tope: 5) { m.herramientaRecorte && m.vistaRecorte != nil } != nil
        exige(abierta, "R no abrió la herramienta de recorte")
        let formaEntera: Double = m.vistaRecorte.map { $0.tamano[0] / $0.tamano[1] } ?? -1
        let entera = await esperar { abs(Guion.forma(m.editada) - formaEntera) < 0.02 } != nil
        exige(entera, "con la herramienta, la vista no es la foto entera: \(Guion.forma(m.editada)) frente a \(formaEntera)")
        await comprobarLienzoG3(formaEntera, "la foto entera")
        exige(m.undoManager?.undoActionName == "Recorte", "abrir la herramienta dejó un paso de deshacer")
        m.zoom(.ajustar)
        try? await Task.sleep(for: .milliseconds(300))
        return (info.width, info.height, antes)
    }

    /// La opción de la barra de menús con ese título, tal como está (sin abrir su menú, que la pondría al día).
    func opcionDeMenu(_ titulo: String, en menu: NSMenu? = NSApp.mainMenu) -> NSMenuItem? {
        for i in menu?.items ?? [] {
            if i.title == titulo { return i }
            if let s = opcionDeMenu(titulo, en: i.submenu) { return s }
        }
        return nil
    }

    /// Diagnóstico de los menús: si cada opción existe en la barra, si está activa y su tecla, y si la app tiene el foco.
    func estadoMenusG3() -> String {
        var r: [String] = []
        for titulo in ["Recortar y enderezar", "Cerrar la herramienta de recorte", "Cambiar la guía", "Girar a la derecha",
                       "Quitar motas y retocar", "Cerrar la herramienta de retocar"] {
            if let i = opcionDeMenu(titulo) { r.append("\(titulo)=\(i.isEnabled ? "sí" : "no")[\(i.keyEquivalent)]") }
        }
        return "activa \(NSApp.isActive) clave \(NSApp.keyWindow != nil) " + r.joined(separator: " ")
    }

    /// El lienzo toma el tamaño nuevo cuando SwiftUI vuelve a pintar el visor, después del cambio del modelo: se espera.
    private func comprobarLienzoG3(_ forma: Double, _ que: String) async {
        let mide = { () -> Bool in
            let b: CGRect = self.lienzo()?.bounds ?? .zero
            return b.height > 0 && abs(Double(b.width) / Double(b.height) - forma) < 1e-6
        }
        let bien = await esperar(tope: 5) { mide() } != nil
        exige(bien, "el lienzo no mide \(que): \(lienzo()?.bounds ?? .zero)")
    }

    /// El gesto `k`: 0, la esquina de abajo a la derecha hacia dentro; 1, el lado derecho hacia fuera; 2, mover el recorte;
    /// 3, girar desde fuera, a la izquierda del centro, 20° en el sentido de las agujas (hacia arriba por la izquierda: el
    /// puntero cruza ±π alrededor del pivote; el enderezado va al revés, −20°).
    private func planG3(_ m: Modelo, _ k: Int, _ tam: CGSize, _ ancho: Int, _ alto: Int) -> GestoG3? {
        guard let d = m.revelado, let v = m.vistaRecorte else { return nil }
        let asas = v.asas(en: tam)
        let c = v.centro(en: tam)
        if k == 3 {
            let puntos = Guion.arco(centro: c, radio: Double(c.x) - 0.03 * Double(tam.width), desde: 180, grados: 20)
            let desde: [String: Any] = ["rect": v.rect, "angle": v.angulo]
            let angulo: Double = ((v.angulo - 20) * 100).rounded() / 100
            let e = Guion.ordenLightcraft(d, "crop.straighten", ["angle": angulo, "from": desde], ancho: ancho, alto: alto)
            return GestoG3(nombre: "Enderezar", puntos: puntos, esperado: e, rectAntes: v.rect, anguloAntes: v.angulo)
        }
        let asa = [2, 5, 8][k]
        let de = k == 2 ? c : asas[asa]
        let delta: [CGPoint] = [CGPoint(x: -0.08, y: -0.06), CGPoint(x: 0.1, y: 0), CGPoint(x: -0.04, y: 0.03)]
        let a = CGPoint(x: de.x + delta[k].x * tam.width, y: de.y + delta[k].y * tam.height)
        let puntos = Guion.trayecto(de, a)
        let e = Guion.arrastreLightcraft(d, v, asa: asa, puntos, tam: tam, ancho: ancho, alto: alto)
        return GestoG3(nombre: k == 2 ? "Mover el recorte" : "Recortar", puntos: puntos, esperado: e, rectAntes: v.rect,
                       anguloAntes: v.angulo)
    }

    /// Tras soltar: el recorte es el que da Lightcraft para ese gesto, cambió, y es un paso de deshacer con su nombre.
    private func comprobarG3(_ m: Modelo, _ k: Int, _ g: GestoG3) -> String {
        let hecho = m.vistaRecorte
        var igual = false
        if let h = hecho, let q = g.esperado {
            igual = Guion.casi(h.rect, q.rect) && abs(h.angulo - q.angulo) < 1e-9 && (h.rect != g.rectAntes || h.angulo != g.anguloAntes)
        }
        exige(igual, "G3, gesto \(k) («\(g.nombre)»): dejó \(Guion.describir(hecho)), Lightcraft \(Guion.describir(g.esperado)), aviso \(m.avisoRecorte ?? "-")")
        let ofrece = m.undoManager?.undoActionName ?? "-"
        exige(ofrece == g.nombre, "G3, gesto \(k): deshacer ofrece «\(ofrece)», no «\(g.nombre)»")
        exige(!m.girandoRecorte && m.gestoRecorte == nil, "G3, gesto \(k): el gesto no terminó al soltar")
        return "\(g.nombre): \(Guion.describir(hecho))"
    }

    /// O, ⇧O, A, X, ⌘] y ⌘[ por sus teclas. Devuelve cuántos pasos de deshacer dejaron. ⌘[ y ⌘] van con la tecla que
    /// tenga el menú: SwiftUI la adapta a la distribución del teclado (con la española, «Girar a la derecha» es ⌘´).
    private func teclasG3(_ m: Modelo) async -> Int {
        guard let w = ventanaApp else { return 0 }
        var pasos = 0
        tecla("o", 31, w)
        exige(m.guiaRecorte == "grid", "O no pasó de tercios a la rejilla: \(m.guiaRecorte) (\(estadoMenusG3()))")
        tecla("O", 31, w, [.shift])
        exige(m.orientacionGuia == 1, "⇧O no cambió la orientación de la guía: \(m.orientacionGuia)")
        tecla("o", 31, w, [.command, .option])
        exige(m.guiaRecorte == "grid", "⌘⌥O cambió la guía: \(m.guiaRecorte)")
        tecla("a", 0, w)
        await finDeEvento("A")
        let bloqueada: [Int]? = m.vistaRecorte?.proporcion
        exige(bloqueada != nil && m.undoManager?.undoActionName == "Bloquear la proporción", "A no bloqueó la proporción: \(String(describing: bloqueada))")
        if bloqueada != nil { pasos += 1 }
        tecla("x", 7, w)
        await finDeEvento("X")
        let girada: [Int]? = bloqueada.map { [$0[1], $0[0]] }
        exige(girada != nil && girada == m.vistaRecorte?.proporcion, "X no giró la proporción: \(String(describing: m.vistaRecorte?.proporcion))")
        if m.undoManager?.undoActionName == "Girar la proporción" { pasos += 1 }
        let tamano: [Double] = m.vistaRecorte?.tamano ?? []
        let derecha = teclaDeMenuG3("Girar a la derecha"), izquierda = teclaDeMenuG3("Girar a la izquierda")
        exige(!derecha.isEmpty && !izquierda.isEmpty, "sin las teclas de girar en el menú: «\(derecha)» «\(izquierda)»")
        tecla(derecha, 30, w, [.command])
        await finDeEvento("⌘]")
        exige(m.vistaRecorte?.tamano == Array(tamano.reversed()), "⌘\(derecha) no giró la foto: \(m.vistaRecorte?.tamano ?? [])")
        if m.undoManager?.undoActionName == "Girar a la derecha" { pasos += 1 }
        tecla(izquierda, 33, w, [.command])
        await finDeEvento("⌘[")
        exige(m.vistaRecorte?.tamano == tamano, "⌘\(izquierda) no la devolvió: \(m.vistaRecorte?.tamano ?? [])")
        if m.undoManager?.undoActionName == "Girar a la izquierda" { pasos += 1 }
        return pasos
    }

    /// La tecla de una opción de la barra de menús, como la ha puesto SwiftUI; vacía si no está.
    func teclaDeMenuG3(_ titulo: String) -> String {
        func buscar(_ menu: NSMenu?) -> NSMenuItem? {
            for i in menu?.items ?? [] {
                if i.title == titulo { return i }
                if let s = buscar(i.submenu) { return s }
            }
            return nil
        }
        return buscar(NSApp.mainMenu)?.keyEquivalent ?? ""
    }

    /// Intro cierra la herramienta: la vista vuelve al recorte, y con ella la miniatura, el antes y la exportación. Devuelve
    /// el tamaño exportado.
    private func cerrarG3(_ m: Modelo) async -> String {
        guard let w = ventanaApp else { return "-" }
        tecla("\r", 36, w)
        exige(await esperar(tope: 5) { !m.herramientaRecorte } != nil, "Intro no cerró la herramienta")
        guard let vf = m.vistaRecorte else {
            exige(false, "G3: sin vista al cerrar")
            return "-"
        }
        let formaRecorte: Double = vf.recortado[0] / vf.recortado[1]
        let alRecorte = await esperar { abs(Guion.forma(m.editada) - formaRecorte) < 0.02 } != nil
        exige(alRecorte, "al cerrar, la vista no es el recorte: \(Guion.forma(m.editada)) frente a \(vf.recortado)")
        await comprobarLienzoG3(formaRecorte, "el recorte")
        let guia = m.guiaRecorte
        tecla("o", 31, w)
        exige(m.guiaRecorte == guia, "con la herramienta cerrada, O cambió la guía: \(m.guiaRecorte)")
        await miniaturasAlDia("recorte", m)
        m.comparar = true
        let antesIgual = await esperar { m.original != nil && abs(Guion.forma(m.original) - Guion.forma(m.editada)) < 0.02 } != nil
        exige(antesIgual, "el antes no tiene el encuadre del recorte: \(Guion.forma(m.original)) frente a \(Guion.forma(m.editada))")
        m.comparar = false
        await m.exportar(formato: .tiff16, a: dir.appendingPathComponent("recortada.tif"))
        return comprobarExportacionG3(m.ultimaExportacion, vf)
    }

    private func comprobarExportacionG3(_ e: InformeExportacion?, _ vf: VistaRecorte) -> String {
        guard let e else {
            exige(false, "no hubo exportación")
            return "-"
        }
        // El tamaño nativo es fraccionario; la exportación lo redondea (`Session::export_size`, como Lightcraft).
        let ew = max(vf.recortado[0].rounded(), 1), eh = max(vf.recortado[1].rounded(), 1)
        exige(Double(e.width) == ew && Double(e.height) == eh,
              "la exportación no tiene el tamaño del recorte: \(e.width) × \(e.height) frente a \(vf.recortado) redondeado")
        return "\(e.width) × \(e.height)"
    }

    /// Se deshace todo, paso a paso: vuelve el documento de antes.
    private func deshacerG3(_ m: Modelo, pasos: Int, antes: Documento) async {
        for k in 0..<pasos {
            undo?.undo()
            await finDeEvento("deshacer \(k)")
        }
        exige(m.documento == antes, "deshacer los \(pasos) pasos del recorte no devolvió el documento de antes")
    }

    /// La forma (ancho ÷ alto) de una imagen; −1 sin imagen.
    private static func forma(_ i: CGImage?) -> Double {
        guard let i, i.height > 0 else { return -1 }
        return Double(i.width) / Double(i.height)
    }

    /// Cinco puntos de `a` a `b`.
    private static func trayecto(_ a: CGPoint, _ b: CGPoint) -> [CGPoint] {
        var r: [CGPoint] = []
        for k in 0...4 {
            let f = CGFloat(k) / 4
            r.append(CGPoint(x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f))
        }
        return r
    }

    /// Cinco puntos de un arco alrededor de `centro`, de `desde` grados a `desde + grados` (en el lienzo, con y hacia abajo:
    /// más grados es el sentido de las agujas).
    private static func arco(centro c: CGPoint, radio: Double, desde: Double, grados: Double) -> [CGPoint] {
        var r: [CGPoint] = []
        for j in 0...4 {
            let a = (desde + grados * Double(j) / 4) * Double.pi / 180
            r.append(CGPoint(x: Double(c.x) + radio * cos(a), y: Double(c.y) + radio * sin(a)))
        }
        return r
    }

    /// Lo que deja una orden de recorte de Lightcraft sobre `d`, calculado con CedarKit (sin la app).
    private static func ordenLightcraft(_ d: DocumentoRevelado, _ orden: String, _ parametros: [String: Any], ancho: Int, alto: Int) -> VistaRecorte? {
        guard let datos = try? JSONSerialization.data(withJSONObject: parametros),
              let r = try? d.recortando(orden, String(decoding: datos, as: UTF8.self), ancho: ancho, alto: alto) else { return nil }
        return try? r.vistaRecorte(ancho: ancho, alto: alto)
    }

    /// Lo que deja arrastrar el asa `h` por `puntos` (del lienzo de `tam`) según Lightcraft: `crop.drag` desde el primero
    /// hasta el último, llevados al recorte con su ángulo al empezar.
    private static func arrastreLightcraft(_ d: DocumentoRevelado, _ v: VistaRecorte, asa h: Int, _ puntos: [CGPoint], tam: CGSize,
                                           ancho: Int, alto: Int) -> VistaRecorte? {
        guard let p0 = puntos.first, let p1 = puntos.last else { return nil }
        let n0 = CGPoint(x: p0.x / tam.width, y: p0.y / tam.height), n1 = CGPoint(x: p1.x / tam.width, y: p1.y / tam.height)
        guard let de = try? d.alRecorte(n0, angulo: v.angulo, ancho: ancho, alto: alto),
              let a = try? d.alRecorte(n1, angulo: v.angulo, ancho: ancho, alto: alto) else { return nil }
        let desde: [Double] = [Double(de.x), Double(de.y)]
        let hasta: [Double] = [Double(a.x), Double(a.y)]
        return ordenLightcraft(d, "crop.drag", ["handle": h, "from": desde, "to": hasta, "start": v.rect, "keepRatio": false],
                               ancho: ancho, alto: alto)
    }

    private static func casi(_ a: [Double], _ b: [Double]) -> Bool {
        guard a.count == b.count, !a.isEmpty else { return false }
        for (x, y) in zip(a, b) where abs(x - y) > 1e-6 { return false }
        return true
    }

    static func describir(_ v: VistaRecorte?) -> String {
        guard let v else { return "-" }
        let r: [String] = v.rect.map { String(format: "%.4f", $0) }
        return "\(r) \(v.angulo)°"
    }
}
