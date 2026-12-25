import AppKit
import CedarKit

/// T034: la perspectiva guiada, conducida como la persona. El criterio, en `docs/PENDIENTES.md`; lo que hace la cuenta lo juzga el motor
/// (`tests/lineas.rs`, contra Lightcraft).
extension Guion {
    func lineasT034(_ m: Modelo, _ p3: Foto) async {
        if m.seleccion != p3.id { await m.seleccionar(p3.id) }
        _ = await esperar(tope: 5) { m.seleccion == p3.id && m.editada != nil && m.revelado != nil && self.lienzo() != nil }
        guard let w = ventanaApp, m.revelado != nil, lienzo() != nil, m.info != nil else {
            exige(false, "T034, guiada: sin ventana, sin lienzo o sin revelado de 0.2")
            return
        }
        let (t0, partida, desplegadas) = (Date(), m.documento, m.desplegadas)
        m.elegirControl(nil)
        (m.verAntes, m.comparar, m.herramientaRecorte, m.herramientaRetocar) = (false, false, false, false)
        m.desplegadas = []
        m.zoom(.ajustar)
        _ = w.makeFirstResponder(nil)
        await teclaConElMenuAtrasado(m, w)
        // ⇧T la abre, con «Geometría» desplegada y la perspectiva en guiada; al abrirla, sólo ese paso.
        tecla("T", 17, w, .shift)
        exige(await esperar(tope: 4) { self.lienzo()?.lineas != nil } != nil, "T034, guiada: ⇧T no pone las líneas en el visor")
        await finDeEvento("guiada, abrir")
        exige(m.herramientaLineas && m.vistaRecorte?.perspectiva == "guided" && m.desplegadas.contains("geometria"),
              "T034, guiada: al abrirla, \(m.vistaRecorte?.perspectiva ?? "-"), secciones \(m.desplegadas)")
        var pasos = m.documento == partida ? 0 : 1
        pasos += await dibujarLineasT034(m)
        await moverLineasT034(m, w)
        await capturar("10_guiada")
        // Supr quita la elegida, en un paso.
        let (conDos, elegida) = (m.documento, m.lineaElegida)
        exige(elegida != nil && m.vistaLineas.count == 2, "T034, guiada: antes de Supr, \(m.vistaLineas.count) líneas y elegida \(String(describing: elegida))")
        tecla("\u{F728}", 117, w, .function)
        await finDeEvento("guiada, Supr")
        exige(m.vistaLineas.count == 1 && m.lineaElegida == nil, "T034, guiada: Supr deja \(m.vistaLineas.count) líneas")
        undo?.undo()
        await finDeEvento("guiada, deshacer Supr")
        exige(m.documento == conDos, "T034, guiada: deshacer Supr no devuelve la línea")
        // Esc la guarda, y las líneas siguen en el documento; abrirla otra vez no cambia nada. El recorte la cierra.
        tecla("\u{1B}", 53, w)
        exige(await esperar(tope: 4) { self.lienzo()?.lineas == nil } != nil && !m.herramientaLineas, "T034, guiada: Esc no guarda la herramienta")
        tecla("T", 17, w, .shift)
        exige(await esperar(tope: 4) { self.lienzo()?.lineas != nil } != nil && m.documento == conDos, "T034, guiada: volver a abrirla cambia el documento")
        tecla("r", 15, w)
        exige(await esperar(tope: 4) { self.lienzo()?.recorte != nil && self.lienzo()?.lineas == nil } != nil && !m.herramientaLineas,
              "T034, guiada: con el recorte abierto siguen las líneas")
        tecla("\r", 36, w)
        _ = await esperar(tope: 4) { !m.herramientaRecorte }
        for k in 0..<pasos {
            undo?.undo()
            await finDeEvento("guiada, deshacer \(k)")
        }
        exige(m.documento == partida, "T034, guiada: deshacer los \(pasos) pasos no devuelve lo de antes")
        m.desplegadas = desplegadas
        paso("guiada_t034", ["segundos": Date().timeIntervalSince(t0), "pasos": pasos])
    }

    /// Con una foto de 0.1, una tecla deja el menú calculado con R apagada; al pasarla a 0.2, R tiene que valer a la primera (T089). A una
    /// décima de segundo, más deprisa de lo que pulsa nadie: SwiftUI tarda menos de 20 ms en saber que ha cambiado, y sólo la primera vez.
    private func teclaConElMenuAtrasado(_ m: Modelo, _ w: NSWindow) async {
        await conCopias(m, [("vieja.tif", "p3_16.tif")]) { _ in await teclaEnUnaVieja(m, w) }
    }

    private func teclaEnUnaVieja(_ m: Modelo, _ w: NSWindow) async {
        guard let vieja = m.fotos.first(where: { $0.nombre == "vieja.tif" }), let b = m.biblioteca,
              (try? b.guardar(DocumentoEdicion.neutro, foto: vieja.id)) != nil else { return exige(false, "T089: sin una foto con un revelado de 0.1") }
        await m.seleccionar(vieja.id)
        exige(await esperar(tope: 4) { m.editada != nil } != nil && m.revelado == nil, "T089: la de 0.1 no se abre")
        tecla("m", 46, w)
        await finDeEvento("T089, una tecla en 0.1")
        m.pasarARevelado02()
        exige(await esperar(tope: 4) { m.revelado != nil } != nil, "T089: no pasa a 0.2")
        try? await Task.sleep(for: .milliseconds(100))
        let atrasado = NSApp.mainMenu?.items.compactMap(\.submenu).flatMap(\.items).first { $0.title == "Recortar y enderezar" }?.isEnabled == false
        tecla("r", 15, w)
        exige(m.herramientaRecorte, "T089: la primera R no abre el recorte (menú atrasado: \(atrasado))")
        m.herramientaRecorte = false
        await finDeEvento("T089, sin recorte")
        paso("menu_atrasado_t089", ["lo_estaba": atrasado])
    }

    private func enLienzo(_ p: CGPoint) -> CGPoint { lienzo().map { CGPoint(x: p.x * $0.bounds.width, y: p.y * $0.bounds.height) } ?? .zero }

    private func arrastra(_ a: CGPoint, _ b: CGPoint, _ que: String) async {
        let (p, q) = (enLienzo(a), enLienzo(b))
        if let e = arrastrarEnVisor([p, CGPoint(x: (p.x + q.x) / 2, y: (p.y + q.y) / 2), q], porLaApp: true) { exige(false, "T034, guiada, \(que): \(e)") }
        await finDeEvento("guiada, \(que)")
    }

    /// Dos líneas torcidas, con el ratón: cada una es un paso, deja el documento que da el motor con los mismos puntos, y con las dos, la
    /// foto las enseña verticales. Un arrastre de 2 px y un clic en el vacío no dibujan.
    private func dibujarLineasT034(_ m: Modelo) async -> Int {
        guard let i = m.info else { return 0 }
        for (k, (a, b)) in [(CGPoint(x: 0.3, y: 0.2), CGPoint(x: 0.34, y: 0.8)), (CGPoint(x: 0.7, y: 0.2), CGPoint(x: 0.66, y: 0.8))].enumerated() {
            let antes = m.revelado
            await arrastra(a, b, "dibujar \(k)")
            let esperado = try? antes?.conLinea(.dibujar(a, b), ancho: i.width, alto: i.height).vistaLineas(ancho: i.width, alto: i.height)
            exige(m.vistaLineas.count == k + 1 && cercanas(m.vistaLineas, esperado ?? []), "T034, guiada: dibujada \(m.vistaLineas), del motor \(esperado ?? [])")
            exige(m.lineaElegida == AgarreLinea(linea: k, extremo: 1), "T034, guiada: la recién dibujada no queda elegida: \(String(describing: m.lineaElegida))")
            exige(undo?.undoActionName == "Perspectiva guiada", "T034, guiada: el paso se llama «\(undo?.undoActionName ?? "-")»")
            _ = await esperar(tope: 3) { m.editada != nil && self.lienzo()?.lineas?.dibujo.lineas == m.vistaLineas }
            try? await Task.sleep(for: .milliseconds(200))
        }
        for l in m.vistaLineas { exige(abs((l.a?.x ?? 0) - (l.b?.x ?? 1)) < 1e-6, "T034, guiada: la línea no queda vertical: \(l)") }
        let doc = m.documento
        await arrastra(CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.5 + 2 / (lienzo()?.bounds.width ?? 1000) / (lienzo()?.enclosingScrollView?.magnification ?? 1), y: 0.5), "2 px")
        exige(m.documento == doc && m.lineaElegida == nil, "T034, guiada: un clic en el vacío dibuja, o no suelta la elegida")
        return 2
    }

    private func cercanas(_ a: [LineaPerspectiva], _ b: [LineaPerspectiva]) -> Bool {
        a.count == b.count && zip(a, b).allSatisfy { x, y in
            [0, 1].allSatisfy { e in x[e].flatMap { p in y[e].map { hypot(p.x - $0.x, p.y - $0.y) < 1e-6 } } ?? false }
        }
    }

    /// Un clic en medio de una elige su extremo más cercano; Tab pasa por los cuatro; y diez pasos de flecha (⇧, o mantenida) dejan lo
    /// mismo que el ratón hasta ese punto, cada vez en un paso.
    private func moverLineasT034(_ m: Modelo, _ w: NSWindow) async {
        guard m.vistaLineas.count == 2, let a = m.vistaLineas[0].a, let b = m.vistaLineas[0].b, let img = m.editada else {
            exige(false, "T034, guiada: sin las dos líneas")
            return
        }
        let cerca = CGPoint(x: a.x + (b.x - a.x) * 0.3, y: a.y + (b.y - a.y) * 0.3)
        await arrastra(cerca, cerca, "clic en la línea")
        exige(m.lineaElegida == AgarreLinea(linea: 0, extremo: 0), "T034, guiada: el clic en la línea elige \(String(describing: m.lineaElegida))")
        var vuelta: [AgarreLinea?] = []
        for _ in 0..<4 {
            tecla("\t", 48, w)
            vuelta.append(m.lineaElegida)
        }
        exige(vuelta == [.init(linea: 0, extremo: 1), .init(linea: 1, extremo: 0), .init(linea: 1, extremo: 1), .init(linea: 0, extremo: 0)],
              "T034, guiada: Tab pasa por \(vuelta)")
        let doc = m.documento, p = VistaMascara.paso(dx: 10, dy: 0, en: CGSize(width: img.width, height: img.height))
        await arrastra(a, CGPoint(x: a.x + p.dx, y: a.y + p.dy), "mover un extremo")
        let raton = m.vistaLineas
        exige(m.documento != doc && raton.count == 2, "T034, guiada: el ratón no mueve el extremo")
        for mantenida in [false, true] {
            undo?.undo()
            await finDeEvento("guiada, deshacer el movimiento")
            exige(m.documento == doc, "T034, guiada: un deshacer no devuelve lo de antes de moverlo")
            m.elegirLinea(AgarreLinea(linea: 0, extremo: 0))
            _ = await esperar(tope: 3) { self.lienzo()?.lineas?.dibujo.elegida == m.lineaElegida }
            if mantenida { flecha(124, w, repeticiones: 9) } else { flecha(124, w, mayus: true) }
            await finDeEvento("guiada, flecha")
            exige(cercanas(m.vistaLineas, raton), "T034, guiada: con la flecha \(m.vistaLineas), con el ratón \(raton)")
            exige(m.lineaElegida == AgarreLinea(linea: 0, extremo: 0), "T034, guiada: la flecha suelta el extremo")
        }
        undo?.undo()
        await finDeEvento("guiada, deshacer la mantenida")
        exige(m.documento == doc, "T034, guiada: la flecha mantenida deja más de un paso")
        m.elegirLinea(AgarreLinea(linea: 0, extremo: 0))
    }
}
