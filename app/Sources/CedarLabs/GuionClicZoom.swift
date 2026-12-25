import AppKit
import CedarKit

/// Acercar con un clic, la mano y el navegador (T092), con el ratón y la barra espaciadora. Se mira qué punto de la foto queda bajo el
/// puntero y qué recibe la herramienta, no lo que dice el modelo.
extension Guion {
    /// Un suceso del ratón en un punto de la ventana, por la aplicación.
    private func raton(_ tipo: NSEvent.EventType, _ p: NSPoint, _ w: NSWindow) {
        if let e = NSEvent.mouseEvent(with: tipo, location: p, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                      context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) { NSApp.sendEvent(e) }
    }
    private func pulsa(_ p: NSPoint, _ w: NSWindow) { raton(.leftMouseDown, p, w); raton(.leftMouseUp, p, w) }
    private func arrastra(_ de: NSPoint, _ a: NSPoint, _ w: NSWindow, pasos: Int = 6) {
        raton(.leftMouseDown, de, w)
        for i in 1...pasos { let t = CGFloat(i) / CGFloat(pasos); raton(.leftMouseDragged, NSPoint(x: de.x + (a.x - de.x) * t, y: de.y + (a.y - de.y) * t), w) }
        raton(.leftMouseUp, a, w)
    }
    /// Lo mismo sobre algo de SwiftUI, que atiende al ratón en la vuelta siguiente del bucle.
    private func arrastraDespacio(_ de: NSPoint, _ a: NSPoint, _ w: NSWindow, pasos: Int = 6) async {
        raton(.leftMouseDown, de, w)
        for i in 1...max(pasos, 1) where de != a {
            try? await Task.sleep(for: .milliseconds(16))
            let t = CGFloat(i) / CGFloat(pasos)
            raton(.leftMouseDragged, NSPoint(x: de.x + (a.x - de.x) * t, y: de.y + (a.y - de.y) * t), w)
        }
        try? await Task.sleep(for: .milliseconds(16))
        raton(.leftMouseUp, a, w)
        try? await Task.sleep(for: .milliseconds(16))
    }
    private func espacio(_ tipo: NSEvent.EventType, _ w: NSWindow, repetida: Bool = false, t: Double = ProcessInfo.processInfo.systemUptime) {
        if let e = NSEvent.keyEvent(with: tipo, location: .zero, modifierFlags: [], timestamp: t, windowNumber: w.windowNumber, context: nil, characters: " ",
                                    charactersIgnoringModifiers: " ", isARepeat: repetida, keyCode: 49) { NSApp.sendEvent(e) }
    }

    func clicZoomT092(_ m: Modelo) async {
        guard let w = ventanaApp else { return exige(false, "clic: sin ventana") }
        let navegador = m.mostrarNavegador
        m.mostrarNavegador = true
        defer { m.mostrarNavegador = navegador }
        await conCopias(m, [("clic_grande.tif", "grande/banco_12mp.tif"), ("clic_pequena.tif", "p3_16.tif")]) { u in
            guard let f = await abreClic(m, u[0]) else { return exige(false, "clic: no se abre la foto grande") }
            await clicYMano(m, w)
            await conDivision(m, w)
            await conHerramientas(m, w)
            await elNavegador(m, w)
            // Y en una ventana ancha, donde el marco es mayor.
            if let p = w.screen?.visibleFrame, p.width > w.frame.width + 100 {
                let marco = w.frame
                w.setFrame(p, display: true)
                try? await Task.sleep(for: .milliseconds(500))
                await elNavegador(m, w)
                w.setFrame(marco, display: true)
                try? await Task.sleep(for: .milliseconds(500))
            }
            await dosFotos(m, w, f, u[1])
            await pequena(m, w, u[1])
        }
    }

    private func abreClic(_ m: Modelo, _ url: URL) async -> Foto? {
        guard let f = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else { return nil }
        if m.seleccion != f.id { await m.seleccionar(f.id) }
        m.espacio = .darkroom
        if m.revelado == nil { m.pasarARevelado02() }
        m.zoom(.ajustar)
        guard await esperar(tope: 15, { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento && (self.lienzo()?.bounds.width ?? 0) > 1 }) != nil else { return nil }
        try? await Task.sleep(for: .milliseconds(250))
        ventanaApp?.makeFirstResponder(nil)
        return f
    }

    private var visorClic: ScrollVisor? { lienzo()?.enclosingScrollView as? ScrollVisor }
    /// Un punto de la foto, de 0 a 1, en la ventana; y al revés.
    private func enVentana(_ x: Double, _ y: Double) -> NSPoint { lienzo().map { $0.convert(CGPoint(x: x * $0.bounds.width, y: y * $0.bounds.height), to: nil) } ?? .zero }
    private func enFoto(_ p: NSPoint) -> CGPoint { lienzo().map { let q = $0.convert(p, from: nil); return CGPoint(x: q.x / $0.bounds.width, y: q.y / $0.bounds.height) } ?? .zero }
    private func entera(_ que: String) async {
        exige(await esperar(tope: 3) { self.visorClic.map { abs($0.magnification / ($0.aumentoAjustado ?? 0) - 1) < 1e-3 } ?? false } != nil, "clic, \(que): no se ve entera, sino al \(visorClic?.magnification ?? 0)")
    }
    private func cien(_ m: Modelo, _ que: String) async {
        exige(await esperar(tope: 3) { self.visorClic?.magnification == 1 && m.aumento == 1 } != nil, "clic, \(que): se queda en \(visorClic?.magnification ?? 0) (el modelo, \(m.aumento)) y va al 100 %")
    }

    // MARK: Z1 y Z2

    private func clicYMano(_ m: Modelo, _ w: NSWindow) async {
        guard let s = visorClic, let l = lienzo() else { return exige(false, "clic: sin visor") }
        let documento = m.documento
        await entera("al empezar")
        for (x, y) in [(0.3, 0.6), (0.72, 0.35), (0.5, 0.5), (0.02, 0.97)] {
            let p = enVentana(x, y)
            pulsa(p, w)
            await cien(m, "en \(x), \(y)")
            let q = enFoto(p), v = s.contentView.bounds
            // Bajo el puntero, a un punto de pantalla; o la foto está en su borde.
            for (que, va, debe, largo, desde, hasta) in [("x", q.x, x, l.bounds.width, v.minX, v.maxX), ("y", q.y, y, l.bounds.height, v.minY, v.maxY)] {
                let bien = abs(va - debe) * largo <= 1 || desde <= 0.5 || hasta >= largo - 0.5
                exige(bien, "clic en \(x), \(y): bajo el puntero queda \(que) = \(va)")
            }
            pulsa(p, w)
            await entera("el segundo en \(x), \(y)")
        }
        // Entera, arrastrar no la mueve ni la acerca.
        let antes = s.contentView.bounds
        arrastra(enVentana(0.4, 0.4), enVentana(0.6, 0.6), w)
        try? await Task.sleep(for: .milliseconds(150))
        exige(s.contentView.bounds == antes, "clic: entera, arrastrar la mueve de \(antes) a \(s.contentView.bounds)")
        // Al 100 %, el punto cogido va con la mano, y al soltar no cuenta como un clic.
        pulsa(enVentana(0.5, 0.5), w)
        await cien(m, "antes de arrastrar")
        let c = NSPoint(x: enVentana(0.5, 0.5).x, y: enVentana(0.5, 0.5).y), de = enFoto(c), a = NSPoint(x: c.x + 130, y: c.y - 75)
        arrastra(c, a, w)
        let ahi = enFoto(a)
        exige(max(abs(ahi.x - de.x) * l.bounds.width, abs(ahi.y - de.y) * l.bounds.height) <= 1, "clic: el punto cogido, \(de), acaba en \(ahi)")
        try? await Task.sleep(for: .milliseconds(150))
        exige(s.magnification == 1, "clic: soltar tras arrastrar cambia el zoom a \(s.magnification)")
        // Más allá del borde no hay nada que enseñar.
        for _ in 0..<12 { arrastra(NSPoint(x: c.x - 250, y: c.y + 150), NSPoint(x: c.x + 250, y: c.y - 150), w) }
        exige(abs(s.contentView.bounds.minX) < 0.6 && abs(s.contentView.bounds.minY) < 0.6, "clic: en la esquina, lo visible empieza en \(s.contentView.bounds.origin)")
        // Moverla no cuesta, ni rehace los menús ni el inspector (Z8).
        let latido = Latido()
        latido.empezar()
        latido.maximo = 0
        var tiempos: [Double] = []
        raton(.leftMouseDown, c, w)
        for i in 0..<60 {
            let t0 = Date()
            raton(.leftMouseDragged, NSPoint(x: c.x - 4 * CGFloat(i), y: c.y + 2 * CGFloat(i)), w)
            CATransaction.flush()
            tiempos.append(Date().timeIntervalSince(t0) * 1000)
            try? await Task.sleep(for: .milliseconds(8))
        }
        raton(.leftMouseUp, NSPoint(x: c.x - 236, y: c.y + 118), w)
        latido.parar()
        let p95 = tiempos.sorted()[56]
        exige(p95 <= 33 && latido.maximo <= 0.1, "clic: mover la foto, p95 \(p95) ms por paso y el hilo principal parado \(latido.maximo) s")
        exige(m.documento == documento, "clic: mirar cambia el revelado")
        // La barra, sin herramienta: alterna al bajar, y mantenida no repite.
        m.zoom(.ajustar)
        await entera("antes de la barra")
        espacio(.keyDown, w)
        await cien(m, "la barra, al bajar")
        // Mantenida, una repetición cada vez: seguidas, varios cambios de aumento quedan en uno.
        for _ in 0..<3 {
            espacio(.keyDown, w, repetida: true)
            try? await Task.sleep(for: .milliseconds(150))
            exige(s.magnification == 1, "clic: mantener la barra vuelve a cambiar el zoom, a \(s.magnification)")
        }
        espacio(.keyUp, w)
        await cien(m, "la barra")
        exige(abs(enFoto(enVentana(0.5, 0.5)).x - 0.5) < 1e-6, "la barra: el centro no sigue en el centro")
        espacio(.keyDown, w); espacio(.keyUp, w)
        await entera("la barra otra vez")
        paso("clic_mano_t092", ["p95_ms": p95, "parado_s": latido.maximo])
    }

    // MARK: Z3

    private func conDivision(_ m: Modelo, _ w: NSWindow) async {
        m.comparar = true
        guard await esperar(tope: 10, { m.divisionVisible && m.original != nil }) != nil else { return exige(false, "clic: no sale la división") }
        try? await Task.sleep(for: .milliseconds(200))
        m.division = 0.5
        try? await Task.sleep(for: .milliseconds(100))
        arrastra(enVentana(0.5, 0.4), enVentana(0.7, 0.4), w)
        exige(await esperar(tope: 2) { abs(m.division - 0.7) < 0.01 } != nil, "clic: la división se queda en \(m.division) y va a 0,7")
        await entera("tras mover la división")
        let division = m.division
        pulsa(enVentana(0.25, 0.5), w)
        await cien(m, "lejos de la división")
        exige(m.division == division, "clic: lejos de la división la lleva a \(m.division)")
        pulsa(enVentana(enFoto(NSPoint(x: w.frame.width / 2, y: w.frame.height / 2)).x, enFoto(NSPoint(x: w.frame.width / 2, y: w.frame.height / 2)).y), w)
        await entera("con la división")
        m.comparar = false
        await finDeEvento("clic, sin división")
        paso("clic_division_t092", ["division": division])
    }

    // MARK: Z4 y Z5

    private func conHerramientas(_ m: Modelo, _ w: NSWindow) async {
        let documento = m.documento, desplegadas = m.desplegadas
        func pincel(_ si: Bool) { (m.desplegadas = si ? [Modelo.seccionMascaras] : desplegadas); m.dibujarMascara(si ? Modelo.clasePincel : nil) }
        for (que, abrir) in [("recorte", { m.herramientaRecorte = $0 }), ("retoque", { m.herramientaRetocar = $0 }), ("líneas", { m.herramientaLineas = $0 }),
                             ("pincel", pincel), ("cuentagotas", { m.cuentagotas = $0 ? .balance : nil })] as [(String, (Bool) -> Void)] {
            abrir(true)
            guard await esperar(tope: 8, { self.lienzo()?.sinHerramienta == false && m.documentoVisto == m.documento }) != nil else { exige(false, "clic, \(que): no se abre"); continue }
            try? await Task.sleep(for: .milliseconds(300))
            m.zoom(.ajustar)
            await entera("\(que), al abrir")
            let pasos = m.undoManager?.undoActionName
            espacio(.keyDown, w)
            exige(m.acople.mano.prestada.puesta, "clic, \(que): la barra no presta la mano")
            let p = enVentana(0.35, 0.45)
            if let l = lienzo(), l.mascaras?.pincel != nil || l.cuadro != nil, let e = NSEvent.mouseEvent(with: .mouseMoved, location: p, modifierFlags: [], timestamp: 0, windowNumber: w.windowNumber,
                                                                                       context: nil, eventNumber: 0, clickCount: 0, pressure: 0) {
                l.mouseMoved(with: e)
                exige(l.punteroPincel == nil, "clic, \(que): con la barra se sigue viendo el círculo")
                if l.cuadro != nil { l.seguidor.mouseMoved(with: e) }
                exige(l.punteroCuadro == nil, "clic, \(que): con la barra se sigue viendo el cuadro")
            }
            pulsa(p, w)
            await cien(m, "\(que), con la barra")
            exige(max(abs(enFoto(p).x - 0.35), abs(enFoto(p).y - 0.45)) * (lienzo()?.bounds.width ?? 0) <= 2, "clic, \(que): bajo el puntero queda \(enFoto(p))")
            let de = enFoto(p), a = NSPoint(x: p.x + 60, y: p.y + 40)
            arrastra(p, a, w)
            exige(max(abs(enFoto(a).x - de.x), abs(enFoto(a).y - de.y)) * (lienzo()?.bounds.width ?? 0) <= 2, "clic, \(que): con la barra, el punto cogido acaba en \(enFoto(a)) y era \(de)")
            espacio(.keyUp, w)
            await cien(m, "\(que), al soltar la barra")
            exige(!m.acople.mano.prestada.puesta && lienzo()?.sinHerramienta == false, "clic, \(que): al soltar la barra no sigue la herramienta")
            exige(m.documento == documento && m.undoManager?.undoActionName == pasos, "clic, \(que): la herramienta recibió algo: «\(m.undoManager?.undoActionName ?? "")»")
            // Un toque corto alterna; uno largo, no.
            let t = ProcessInfo.processInfo.systemUptime
            espacio(.keyDown, w, t: t); espacio(.keyUp, w, t: t + 0.2)
            await entera("\(que), un toque")
            espacio(.keyDown, w, t: t); espacio(.keyUp, w, t: t + 0.9)
            try? await Task.sleep(for: .milliseconds(150))
            await entera("\(que), una pulsación larga")
            // Con el ratón usado, soltarla enseguida no es un toque: se queda donde ha llevado el clic.
            espacio(.keyDown, w); pulsa(enVentana(0.5, 0.5), w); espacio(.keyUp, w)
            try? await Task.sleep(for: .milliseconds(150))
            await cien(m, "\(que), un clic rápido con la barra")
            m.zoom(.ajustar)
            await entera("\(que), tras el clic rápido")
            // Si la ventana pierde el teclado con la barra apretada, no sube aquí: la mano se suelta sola.
            espacio(.keyDown, w)
            exige(m.acople.mano.prestada.puesta, "clic, \(que): la barra no presta la mano")
            NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: w)
            exige(await esperar(tope: 2) { !m.acople.mano.prestada.puesta } != nil, "clic, \(que): sin el teclado, la mano sigue prestada")
            espacio(.keyUp, w)
            // Cerrarla con la barra apretada no deja la mano puesta.
            espacio(.keyDown, w)
            abrir(false)
            exige(await esperar(tope: 3) { !m.acople.mano.prestada.puesta } != nil, "clic, \(que): cerrada, la mano sigue prestada")
            espacio(.keyUp, w)
            _ = await esperar(tope: 5) { self.lienzo()?.sinHerramienta == true }
            await finDeEvento("clic, \(que)")
            exige(m.documento == documento, "clic, \(que): abrir y cerrar cambia el revelado")
        }
        // Donde se escribe, un espacio; en un botón, el botón; en Studio, nada.
        let campo = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 22)), boton = NSButton(frame: NSRect(x: 0, y: 30, width: 80, height: 22))
        var pulsado = 0
        let diana = DianaDePrueba { pulsado += 1 }
        (boton.target, boton.action) = (diana, #selector(DianaDePrueba.pulsa))
        w.contentView?.addSubview(campo)
        w.contentView?.addSubview(boton)
        await entera("antes de escribir")
        w.makeFirstResponder(campo)
        espacio(.keyDown, w); espacio(.keyUp, w)
        exige(campo.currentEditor()?.string == " ", "clic: en un campo, la barra escribe «\(campo.currentEditor()?.string ?? "nada")»")
        w.makeFirstResponder(boton)
        espacio(.keyDown, w); espacio(.keyUp, w)
        exige(await esperar(tope: 2) { pulsado == 1 } != nil, "clic: con el foco en un botón, la barra lo pulsa \(pulsado) veces")
        await entera("escribiendo y en un botón")
        campo.removeFromSuperview()
        boton.removeFromSuperview()
        w.makeFirstResponder(nil)
        m.espacio = .studio
        espacio(.keyDown, w); espacio(.keyUp, w)
        exige(!m.acople.mano.prestada.puesta, "clic: en Studio, la barra presta la mano")
        m.espacio = .darkroom
        _ = await esperar(tope: 5) { (self.lienzo()?.bounds.width ?? 0) > 1 }
        try? await Task.sleep(for: .milliseconds(150))
        // El visor sigue ahí debajo: la barra no le cambia el aumento sin que se vea.
        await entera("de vuelta de Studio")
        paso("clic_herramientas_t092", [:])
    }

    // MARK: Z7

    private func elNavegador(_ m: Modelo, _ w: NSWindow) async {
        m.zoom(.ajustar)
        await entera("antes del navegador")
        let mano = m.acople.mano
        exige(await esperar(tope: 2) { mano.marco == nil } != nil, "navegador: entera, y hay marco: \(String(describing: mano.marco))")
        await capturar("92_entera")
        pulsa(enVentana(0.3, 0.6), w)
        await cien(m, "para el navegador")
        guard let s = visorClic, let l = lienzo(), let img = m.seleccion.flatMap({ m.miniaturas[$0] }), let tam = NavegadorVisor.tamano(img, m.pixelesVisor) else { return exige(false, "navegador: sin miniatura, o no es de la forma de la foto") }
        func bien(_ que: String) async {
            let v = s.contentView.bounds, quiere = CGRect(x: v.minX / l.bounds.width, y: v.minY / l.bounds.height, width: v.width / l.bounds.width, height: v.height / l.bounds.height)
            exige(await esperar(tope: 2) {
                guard let r = mano.marco else { return false }
                return max(abs(r.minX - quiere.minX), abs(r.width - quiere.width)) * tam.width <= 1 && max(abs(r.minY - quiere.minY), abs(r.height - quiere.height)) * tam.height <= 1
            } != nil, "navegador, \(que): el marco es \(String(describing: mano.marco)) y se ve \(quiere)")
        }
        await bien("al acercar")
        await capturar("92_navegador")
        // Está abajo a la izquierda del visor, a 12 puntos: se pulsa en él.
        let hueco = s.convert(s.bounds, to: nil)
        func enNavegador(_ x: Double, _ y: Double) -> NSPoint { NSPoint(x: hueco.minX + 12 + x * tam.width, y: hueco.minY + 12 + (1 - y) * tam.height) }
        // Fuera del marco, que lleva el centro allí; dentro, cogerlo no lo mueve.
        guard let inicial = mano.marco else { return }
        let px = inicial.maxX + (1 - inicial.maxX) / 2, py = max(inicial.minY / 2, 0.05)
        let (qx, qy) = (min(px, 1 - inicial.width / 2), max(py, inicial.height / 2))
        if let v = w.contentView?.hitTest(enNavegador(px, py)), v is LienzoVisor { exige(false, "navegador: el clic no le llega, sino al visor") }
        await arrastraDespacio(enNavegador(px, py), enNavegador(px, py), w)
        exige(await esperar(tope: 2) { mano.marco.map { abs($0.midX - qx) * tam.width <= 1.5 && abs($0.midY - qy) * tam.height <= 1.5 } ?? false } != nil, "navegador: pulsar en \(px) y \(py) deja el centro en \(mano.marco?.midX ?? -1), \(mano.marco?.midY ?? -1)")
        await bien("al pulsar en él")
        if let r = mano.marco {
            // Cogido por dentro, lejos de su centro, no salta.
            let (gx, gy) = (r.midX + r.width * 0.3, r.midY - r.height * 0.3), (dx, dy) = (-min(0.2, r.minX), min(0.15, 1 - r.maxY))
            exige(dx < -0.05 && dy > 0.05, "navegador: no hay sitio para arrastrarlo desde \(r)")
            await arrastraDespacio(enNavegador(gx, gy), enNavegador(gx + dx, gy + dy), w)
            exige(await esperar(tope: 2) { mano.marco.map { abs($0.midX - (r.midX + dx)) * tam.width <= 1.5 && abs($0.midY - (r.midY + dy)) * tam.height <= 1.5 } ?? false } != nil,
                  "navegador: arrastrar el marco lo lleva de \(r) a \(String(describing: mano.marco))")
        }
        exige(s.magnification == 1, "navegador: cambia el zoom a \(s.magnification)")
        m.mostrarNavegador = false
        try? await Task.sleep(for: .milliseconds(150))
        let antes = s.contentView.bounds
        exige(w.contentView?.hitTest(enNavegador(0.5, 0.5)) is LienzoVisor, "navegador: quitado, sigue llevándose el clic")
        exige(s.contentView.bounds == antes, "navegador: quitarlo mueve la foto")
        m.mostrarNavegador = true
        m.zoom(.ajustar)
        await entera("tras el navegador")
        paso("clic_navegador_t092", ["ancho": tam.width, "alto": tam.height])
    }

    // MARK: Z6

    private func dosFotos(_ m: Modelo, _ w: NSWindow, _ f: Foto, _ otraURL: URL) async {
        guard let otra = m.fotos.first(where: { $0.nombre == otraURL.lastPathComponent }) else { return }
        await m.pulsar(f.id, [])
        await m.pulsar(otra.id, .command)
        await m.seleccionar(f.id)
        _ = await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil }
        tecla("c", 8, w)
        guard await esperar(tope: 10, { m.fija != nil && m.seleccion == otra.id && m.editada != nil && m.documentoVisto == m.documento && m.acople.fijo != nil && m.acople.activo != nil }) != nil,
              let fijo = m.acople.fijo, let activo = m.acople.activo else { return exige(false, "clic: no se pudo comparar") }
        try? await Task.sleep(for: .milliseconds(300))
        // En la fija, que es la grande: van las dos.
        if let l = fijo.documentView {
            pulsa(l.convert(CGPoint(x: l.bounds.width * 0.4, y: l.bounds.height * 0.6), to: nil), w)
            exige(await esperar(tope: 3) { fijo.magnification == 1 && activo.magnification == 1 } != nil, "clic, comparando: \(fijo.magnification) y \(activo.magnification), y van las dos al 100 %")
            let c = NSPoint(x: fijo.convert(fijo.bounds, to: nil).midX, y: fijo.convert(fijo.bounds, to: nil).midY)
            let antes = fijo.contentView.bounds.origin
            arrastra(c, NSPoint(x: c.x + 40, y: c.y + 30), w)
            exige(fijo.contentView.bounds.origin != antes, "clic, comparando: arrastrar no mueve la fija")
            func centro(_ s: ScrollVisor) -> CGPoint { let d = s.documentView?.frame.size ?? .zero, v = s.contentView.bounds; return CGPoint(x: v.midX / d.width, y: v.midY / d.height) }
            let (a, b) = (centro(fijo), centro(activo)), d = activo.documentView?.frame.size ?? .zero, v = activo.contentView.bounds
            // La otra es más pequeña: donde no hay más foto, se queda en su borde o en su centro.
            let suyo = EncuadreVisor(centro: a, aumento: 1).origen(documento: d, hueco: activo.contentView.frame.size, aumento: 1)
            exige(max(abs(suyo.x - v.minX), abs(suyo.y - v.minY)) <= 1, "clic, comparando: la fija mira a \(a) y la otra a \(b)")
        }
        tecla("\u{1B}", 53, w)
        _ = await esperar(tope: 5) { m.fija == nil }
        await finDeEvento("T092, comparando")
        paso("clic_dos_t092", [:])
    }

    /// Una foto que cabe a más del 100 %: un clic la acerca, no la aleja.
    private func pequena(_ m: Modelo, _ w: NSWindow, _ url: URL) async {
        guard await abreClic(m, url) != nil, let s = visorClic, let entera = s.aumentoAjustado else { return exige(false, "clic: no se abre la pequeña") }
        await self.entera("la pequeña")
        pulsa(enVentana(0.5, 0.5), w)
        let debe = PasosZoom.escalones.first { $0 >= 1 && $0 > Double(entera) * 1.001 } ?? 16
        exige(await esperar(tope: 3) { abs(Double(s.magnification) - debe) < 1e-6 } != nil, "clic: la pequeña, entera al \(entera), va al \(s.magnification) y es al \(debe)")
        m.zoom(.ajustar)
        await self.entera("la pequeña, al acabar")
        paso("clic_pequena_t092", ["entera": Double(entera), "va": debe])
    }
}

/// A quien avisa un botón de prueba.
final class DianaDePrueba: NSObject {
    private let hacer: () -> Void
    init(_ h: @escaping () -> Void) { hacer = h }
    @objc func pulsa() { hacer() }
}
