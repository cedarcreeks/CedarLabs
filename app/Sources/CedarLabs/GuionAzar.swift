import AppKit
import CedarKit
import ObjectiveC

/// T090, R6: la ventana a manos de alguien que pulsa lo primero que ve. El criterio, en `docs/PENDIENTES.md`; no va en el guion
/// entero, que tiene que decir siempre lo mismo: `CEDAR_GUION_SOLO=azar`, con `CEDAR_AZAR_SEMILLA` y `CEDAR_AZAR_GESTOS`.
extension Guion {
    /// SplitMix64: la misma semilla, los mismos gestos.
    private struct Dado: RandomNumberGenerator {
        var s: UInt64
        mutating func next() -> UInt64 {
            s &+= 0x9E37_79B9_7F4A_7C15
            var z = s
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }
        mutating func una(_ p: Double) -> Bool { Double.random(in: 0..<1, using: &self) < p }
    }

    /// Si en este gesto el hilo principal ha esperado a un menú abierto o a que se soltara el ratón: ese tiempo no es de la app.
    private static var deLaPrueba = false

    /// Por dónde ha pasado, para saber si ha llegado a algún sitio: opciones de menú, botones y hojas, por su nombre.
    private static var recorrido: [String: Set<String>] = [:]
    private static func pasaPor(_ que: String, _ nombre: String) { recorrido[que, default: []].insert(nombre) }

    /// Segundos desde que alguien usó de verdad el teclado o el ratón. Lo que esta prueba manda a su ventana no cuenta.
    private static func quietoDesde() -> Double { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: CGEventType(rawValue: ~0)!) }

    /// Lo que no se pulsa: lleva a un aparato.
    private static let aparatos = ["Escanear", "cámara", "Fujilink"]
    private static func esDeUnAparato(_ t: String) -> Bool { aparatos.contains { t.localizedCaseInsensitiveContains($0) } }

    /// Sin esto, un clic al azar abre un diálogo del sistema, que no se cierra solo, o el Finder encima de lo que haya.
    private func cortarLoDeFuera(_ m: Modelo) {
        let cancela: @convention(block) (AnyObject) -> Int = { _ in Guion.traza("  (diálogo del sistema, cancelado)"); return NSApplication.ModalResponse.cancel.rawValue }
        for c in [NSSavePanel.self, NSOpenPanel.self] as [AnyClass] {
            class_replaceMethod(c, #selector(NSSavePanel.runModal), imp_implementationWithBlock(cancela), "q@:")
        }
        let abre: @convention(block) (AnyObject, AnyObject) -> Bool = { _, _ in Guion.traza("  (abrir fuera, cortado)"); return true }
        class_replaceMethod(NSWorkspace.self, #selector(NSWorkspace.open(_:) as (NSWorkspace) -> (URL) -> Bool), imp_implementationWithBlock(abre), "B@:@")
        let ensena: @convention(block) (AnyObject, AnyObject) -> Void = { _, _ in Guion.traza("  (el Finder, cortado)") }
        class_replaceMethod(NSWorkspace.self, #selector(NSWorkspace.activateFileViewerSelecting(_:)), imp_implementationWithBlock(ensena), "v@:@")
        m.abrirFinder = { _ in Guion.traza("  (el Finder, cortado)") }
    }

    /// Los caracteres y códigos de las teclas que se usan. ⌘ con las de `sinOrden` cierra la app, toca el portapapeles o va a un aparato.
    private static let teclas: [(String, UInt16)] = [
        ("a", 0), ("s", 1), ("d", 2), ("f", 3), ("h", 4), ("g", 5), ("z", 6), ("x", 7), ("c", 8), ("v", 9), ("b", 11), ("q", 12), ("w", 13),
        ("e", 14), ("r", 15), ("y", 16), ("t", 17), ("1", 18), ("2", 19), ("3", 20), ("4", 21), ("6", 22), ("5", 23), ("+", 24), ("9", 25),
        ("7", 26), ("-", 27), ("8", 28), ("0", 29), ("]", 30), ("o", 31), ("u", 32), ("[", 33), ("i", 34), ("p", 35), ("\r", 36), ("l", 37),
        ("j", 38), ("k", 40), ("\\", 42), (",", 43), ("n", 45), ("m", 46), (".", 47), ("\t", 48), (" ", 49), ("\u{7F}", 51), ("\u{1B}", 53),
        ("\u{F728}", 117), ("\u{F702}", 123), ("\u{F703}", 124), ("\u{F701}", 125), ("\u{F700}", 126),
    ]
    private static let sinOrden: Set<String> = ["q", "w", "h", "m", "o", "c", "x", "v", ",", " ", "\t", "p", "t"]

    private func teclaAlAzar(_ d: inout Dado, _ w: NSWindow, _ n: Int) {
        let (c, k) = Self.teclas.randomElement(using: &d)!
        var f: NSEvent.ModifierFlags = []
        if d.una(0.25) { f.insert(.shift) }
        if d.una(0.2) { f.insert(.option) }
        if d.una(0.25), !Self.sinOrden.contains(c) { f.insert(.command) }
        if f.contains([.command, .option]), c == "1" { f.remove(.option) }  // ⌥⌘1 es la cámara
        // ⇧⌘C copia ajustes, no toca el portapapeles
        if ["c", "v"].contains(c), f.contains(.shift), d.una(0.5) { f.insert(.command) }
        if (123...126).contains(k) {
            let veces = d.una(0.2) ? Int.random(in: 1...12, using: &d) : 0
            Guion.traza("azar \(n): flecha \(k) \(f.rawValue) ×\(veces + 1)")
            return flecha(k, w, mayus: f.contains(.shift), mods: f.subtracting(.shift), repeticiones: veces)
        }
        Guion.traza("azar \(n): tecla \(c.unicodeScalars.first!.value) \(f.rawValue)")
        tecla(f.contains(.shift) ? c.uppercased() : c, k, w, f)
    }

    /// Lo que dice un botón, lo tenga donde lo tenga: los de SwiftUI no siempre lo dejan en `title`.
    private static func nombre(_ b: NSButton) -> String {
        [b.title, b.attributedTitle.string, b.accessibilityLabel() ?? "", b.accessibilityTitle() ?? "", b.toolTip ?? "", b.cell?.accessibilityLabel() ?? ""].joined(separator: "|")
    }

    /// Un punto de lo que se ve bajo la barra de título; la mitad de las veces, dentro de la foto. `nil` si ahí hay un aparato.
    private func puntoAlAzar(_ d: inout Dado, _ w: NSWindow) -> NSPoint? {
        guard let c = w.contentView else { return nil }
        var r = c.convert(c.bounds, to: nil).intersection(w.contentLayoutRect)
        if !w.isSheet, d.una(0.5), let l = lienzo(), l.window === w { r = l.convert(l.visibleRect, to: nil).intersection(r) }
        guard r.width > 4, r.height > 4 else { return nil }
        let p = NSPoint(x: .random(in: r.minX + 1..<r.maxX - 1, using: &d), y: .random(in: r.minY + 1..<r.maxY - 1, using: &d))
        let prohibido = controlesDe(w).contains { x in
            guard let b = x as? NSButton else { return false }
            let n = Self.nombre(b)
            // Los de la cabecera de Studio no dicen quiénes son: dos llevan a un aparato, y los demás se prueban por su menú.
            return (Self.esDeUnAparato(n) || n.allSatisfy { $0 == "|" }) && b.convert(b.bounds, to: nil).insetBy(dx: -6, dy: -6).contains(p)
        }
        return prohibido ? nil : p
    }

    /// Bajar, arrastrar y soltar, encolado antes de mandarlo: un deslizador sigue el ratón en su propio bucle hasta que le llega.
    private func ratonAlAzar(_ d: inout Dado, _ w: NSWindow, _ n: Int, en suyo: NSPoint? = nil) {
        guard let a = suyo ?? puntoAlAzar(&d, w) else { return }
        let clics = d.una(0.2) ? 2 : 1, arrastra = d.una(suyo == nil ? 0.45 : 0.1)
        var f: NSEvent.ModifierFlags = []
        if d.una(0.15) { f.insert(.shift) }
        if d.una(0.15) { f.insert(.option) }
        if d.una(0.1) { f.insert(.command) }
        var recorrido = [a]
        if arrastra {
            for _ in 0..<Int.random(in: 1...12, using: &d) {
                let u = recorrido.last!
                recorrido.append(NSPoint(x: u.x + .random(in: -90...90, using: &d), y: u.y + .random(in: -90...90, using: &d)))
            }
        }
        let bajo = w.contentView?.superview?.hitTest(a).map { v in (v as? NSButton).map { "botón «\(Self.nombre($0))»" } ?? String(describing: type(of: v)) } ?? "nada"
        Guion.traza("azar \(n): \(arrastra ? "arrastra \(recorrido.count) puntos" : "clic ×\(clics)") en \(Int(a.x)),\(Int(a.y)) \(f.rawValue) sobre \(bajo.prefix(60))")
        func evento(_ t: NSEvent.EventType, _ p: NSPoint, _ k: Int) -> NSEvent? {
            NSEvent.mouseEvent(with: t, location: p, modifierFlags: f, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                               context: nil, eventNumber: 0, clickCount: k, pressure: t == .leftMouseUp ? 0 : 1)
        }
        for k in 1...clics {
            for p in recorrido.dropFirst() { evento(.leftMouseDragged, p, k).map { NSApp.postEvent($0, atStart: false) } }
            evento(.leftMouseUp, recorrido.last!, k).map { NSApp.postEvent($0, atStart: false) }
            guard let baja = evento(.leftMouseDown, a, k) else { return }
            if !w.isKeyWindow, let v = w.contentView?.superview?.hitTest(a), !v.acceptsFirstMouse(for: baja) { v.mouseDown(with: baja) } else { NSApp.sendEvent(baja) }
        }
    }

    /// Un botón de los que se ven, por su sitio: a ciegas se acierta pocas veces, y lo que hay detrás de ellos no se prueba.
    private func botonAlAzar(_ d: inout Dado, _ w: NSWindow, _ n: Int) {
        let hay = controlesDe(w).compactMap { $0 as? NSButton }.filter { b in
            let t = Self.nombre(b), r = b.convert(b.bounds, to: nil)
            return !(b is NSPopUpButton) && b.isEnabled && !b.visibleRect.isEmpty && !Self.esDeUnAparato(t) && !t.allSatisfy { $0 == "|" }
                && w.contentLayoutRect.contains(NSPoint(x: r.midX, y: r.midY))
        }
        guard let b = hay.randomElement(using: &d) else { return }
        Self.pasaPor("botones", b.title.isEmpty ? Self.nombre(b) : b.title)
        let r = b.convert(b.bounds, to: nil)
        ratonAlAzar(&d, w, n, en: NSPoint(x: r.midX, y: r.midY))
    }

    /// Otra foto, con una flecha o con lo que hace un clic en su miniatura, y sin esperar a que se abra: el gesto siguiente le cae a medio
    /// abrir. A ciegas se cambiaba de foto una vez cada mil gestos.
    private func otraFotoAlAzar(_ d: inout Dado, _ m: Modelo, _ w: NSWindow, _ n: Int) {
        if d.una(0.5) {
            let der = d.una(0.5)
            Guion.traza("azar \(n): flecha a otra foto, \(der ? "→" : "←")")
            return flecha(der ? 124 : 123, w)
        }
        guard let f = m.ordenVisible.randomElement(using: &d) else { return }
        let mods: NSEvent.ModifierFlags = d.una(0.7) ? [] : d.una(0.5) ? .command : .shift
        Guion.traza("azar \(n): clic en la miniatura de \(f.id), \(mods.rawValue)")
        Task { await m.pulsar(f.id, mods) }
    }

    private func ruedaAlAzar(_ d: inout Dado, _ w: NSWindow, _ n: Int) {
        guard let p = puntoAlAzar(&d, w), let v = w.contentView?.superview?.hitTest(p) else { return }
        let (dx, dy) = (Int32.random(in: -60...60, using: &d), Int32.random(in: -600...600, using: &d))
        Guion.traza("azar \(n): rueda \(dx),\(dy) en \(Int(p.x)),\(Int(p.y))")
        CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: dy, wheel2: dx, wheel3: 0).flatMap(NSEvent.init(cgEvent:)).map(v.scrollWheel)
    }

    /// Las opciones activas de la barra que son de la app (las de AppKit cierran, ocultan o copian) y no de un aparato.
    private func menuAlAzar(_ d: inout Dado, _ n: Int) {
        var rutas: [[String]] = []
        func anda(_ menu: NSMenu, _ ruta: [String]) {
            abrirMenu(menu)
            defer { cerrarMenu(menu) }
            for i in menu.items where i.isEnabled && !i.isSeparatorItem && !Self.esDeUnAparato(i.title) {
                if let s = i.submenu { anda(s, ruta + [i.title]) } else if let a = i.action, NSStringFromSelector(a).contains("menuAction") || ["undo:", "redo:"].contains(NSStringFromSelector(a)) {
                    rutas.append(ruta + [i.title])
                }
            }
        }
        for i in NSApp.mainMenu?.items.dropFirst() ?? [] where !["Ventana", "Window", "Ayuda", "Help"].contains(i.title) { i.submenu.map { anda($0, [i.title]) } }
        Self.recorrido["menús que hay", default: []].formUnion(rutas.map { $0.joined(separator: " ▸ ") })
        // La mitad de las veces, una por la que aún no se ha pasado: hay submenús con muchas, y se llevarían casi todas.
        let nuevas = rutas.filter { !Self.recorrido["menús", default: []].contains($0.joined(separator: " ▸ ")) }
        guard let r = (d.una(0.5) && !nuevas.isEmpty ? nuevas : rutas).randomElement(using: &d) else { return Guion.traza("azar \(n): no hay menús") }
        Self.pasaPor("menús", r.joined(separator: " ▸ "))
        Guion.traza("azar \(n): menú \(r.joined(separator: " ▸ "))")
        _ = elegirEnMenus(r)
    }

    private func desplegableAlAzar(_ d: inout Dado, _ w: NSWindow, _ n: Int) {
        let hay = controlesDe(w).compactMap { $0 as? NSPopUpButton }.filter { $0.isEnabled && !$0.visibleRect.isEmpty && $0.numberOfItems > 1 }
        guard let p = hay.randomElement(using: &d), let t = p.itemTitles.randomElement(using: &d), !Self.esDeUnAparato(t) else { return }
        Guion.traza("azar \(n): desplegable «\(p.title)» → «\(t)»")
        _ = ElectorMenu(p, t).abrirYElegir()
    }

    func azarT090(_ m: Modelo) async {
        let e = ProcessInfo.processInfo.environment
        let semilla = e["CEDAR_AZAR_SEMILLA"].flatMap(UInt64.init) ?? 1, total = e["CEDAR_AZAR_GESTOS"].flatMap(Int.init) ?? 1500
        guard let w = ventanaApp, let b = m.biblioteca, let origen = ficheros.first?.deletingLastPathComponent() else { return exige(false, "azar: sin ventana") }
        let carpeta = dir.appendingPathComponent("azar"), dentro = { (n: String) in carpeta.appendingPathComponent(n) }
        cortarLoDeFuera(m)
        let tamano = m.tamanoMiniaturas
        defer { m.tamanoMiniaturas = tamano }  // se guarda en las preferencias, que son las de quien usa la app
        // Un menú abierto se queda con el hilo principal hasta que se cierra, y aquí no hay quien lo cierre.
        let menus = NotificationCenter.default.addObserver(forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil) { nota in
            nonisolated(unsafe) let menu = nota.object as? NSMenu
            MainActor.assumeIsolated { Guion.deLaPrueba = true }
            let t = Timer(timeInterval: 0.4, repeats: false) { _ in MainActor.assumeIsolated { menu?.cancelTracking() } }
            RunLoop.main.add(t, forMode: .common)
            RunLoop.main.add(t, forMode: .eventTracking)
        }
        defer { NotificationCenter.default.removeObserver(menus) }
        // AppKit sigue el ratón en su propio bucle hasta que se suelta, y una suelta encolada puede habérsela llevado antes otro (una
        // lista se quedó así 280 s, 25-dic): mientras siga, se suelta otra vez, como acabaría haciendo una mano.
        let suelta = Timer(timeInterval: 0.25, repeats: true) { _ in
            MainActor.assumeIsolated {
                Guion.deLaPrueba = true
                guard let v = w.attachedSheet ?? Optional(w), let e = NSEvent.mouseEvent(with: .leftMouseUp, location: v.mouseLocationOutsideOfEventStream, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: v.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 0) else { return }
                NSApp.postEvent(e, atStart: false)
            }
        }
        RunLoop.main.add(suelta, forMode: .eventTracking)
        defer { suelta.invalidate() }
        let copias = [("azar_1.tif", "p3_16.tif"), ("azar_2.jpg", "srgb_q90.jpg"), ("azar_3.tif", "negativo_color_16.tif"), ("azar_4.tif", "negativo_bn_16.tif"), ("azar_5.jpg", "meta_camara.jpg")]
        // Va sola y lo deja todo revuelto: no hay sección después a la que dejarle nada (`conCopias`).
        do {
            try FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
            for (n, de) in copias { try FileManager.default.copyItem(at: origen.appendingPathComponent(de), to: dentro(n)) }
        } catch { return exige(false, "azar: sin copias, \(error)") }
        let urls = copias.map { dentro($0.0) }
        await m.importar(urls)
        do {
            let originales = Dictionary(uniqueKeysWithValues: (urls + ficheros).map { ($0, try? Data(contentsOf: $0)) })
            await cadaHojaConEsc(m, w)
            var d = Dado(s: semilla), latido = Latido(), n = 0, lentos: [String] = [], paradas = 0, estaba = (m.seleccion, m.fotos.count, m.filtro.activo)
            let empezo = ProcessInfo.processInfo.systemUptime
            latido.empezar()
            defer { latido.parar() }
            tandas: while n < total {
                for _ in 0..<50 where n < total {
                    n += 1
                    // Mueve la ventana de la app como si fuera una mano: en cuanto alguien toca el Mac, se acabó.
                    if Self.quietoDesde() < ProcessInfo.processInfo.systemUptime - empezo - 0.5 {
                        exige(false, "azar \(n), semilla \(semilla): han tocado el Mac; se para aquí, y esta pasada no cuenta")
                        break tandas
                    }
                    if let quien = NSApp.modalWindow { exige(false, "azar \(n), semilla \(semilla): queda un diálogo modal: \(quien.title)"); NSApp.abortModal() }
                    let v = w.attachedSheet ?? w
                    for h in hojas(m) { Self.pasaPor("hojas", h) }
                    // Lo que un clic de después taparía, en cada gesto y no sólo al parar.
                    if let r = raro(m) {
                        exige(false, "azar, tras el gesto \(n - 1), semilla \(semilla): \(r)")
                        break tandas
                    }
                    latido.maximo = 0
                    // El latido apunta lo del gesto anterior si acabó justo ahora: cuenta también lo suyo.
                    let deAntes = Guion.deLaPrueba
                    Guion.deLaPrueba = false
                    switch Int.random(in: 0..<100, using: &d) {
                    case ..<24: teclaAlAzar(&d, v, n)
                    case ..<45: ratonAlAzar(&d, v, n)
                    case ..<59: botonAlAzar(&d, v, n)
                    case ..<63: ruedaAlAzar(&d, v, n)
                    case ..<79 where v === w: menuAlAzar(&d, n)
                    case ..<85: desplegableAlAzar(&d, v, n)
                    case ..<96 where v === w: otraFotoAlAzar(&d, m, w, n)
                    default:
                        let a: Modelo.Espacio = d.una(0.5) ? .studio : .darkroom
                        Guion.traza("azar \(n): a \(a.rawValue)")
                        m.espacio = a
                    }
                    try? await Task.sleep(for: .milliseconds(Int.random(in: 0...25, using: &d)))
                    let ahora = (m.seleccion, m.fotos.count, m.filtro.activo)
                    if ahora != estaba { Guion.traza("azar \(n):   activa \(ahora.0.map(String.init) ?? "ninguna"), \(ahora.1) fotos, \(ahora.2 ? "con filtro, \(m.ordenVisible.count) a la vista" : "sin filtro")") }
                    estaba = ahora
                    if latido.maximo > 1, !Guion.deLaPrueba, !deAntes { lentos.append("\(n) (\(Int(latido.maximo * 1000)) ms)") }
                    if m.espacio == .fujilink || m.hojaEscaner {
                        exige(false, "azar \(n), semilla \(semilla): ha llegado a un aparato")
                        m.espacio = .studio
                        m.hojaEscaner = false
                    }
                }
                paradas += 1
                guard await enOrden(m, w, b, "azar \(n), semilla \(semilla)") else { break }
                // Con la biblioteca vacía casi nada hace nada.
                if m.fotos.count < 4 { await m.importar(urls) }
            }
            exige(lentos.isEmpty, "azar, semilla \(semilla): el hilo principal, más de un segundo parado en \(lentos.count) gestos: \(lentos.prefix(5).joined(separator: ", "))")
            await alAcabar(m, b, semilla)
            let cambiados = originales.filter { (try? Data(contentsOf: $0.key)) != $0.value }.map(\.key.lastPathComponent)
            exige(cambiados.isEmpty, "azar, semilla \(semilla): originales cambiados: \(cambiados)")
            let c = { (q: String) in Self.recorrido[q, default: []].count }
            Guion.traza("azar, hojas: \(Self.recorrido["hojas", default: []].sorted()); sin pasar por: \(Self.recorrido["menús que hay", default: []].subtracting(Self.recorrido["menús", default: []]).sorted())")
            paso("azar", ["semilla": semilla, "gestos": n, "paradas": paradas, "menus": c("menús"), "menus_que_hay": c("menús que hay"), "botones": c("botones"), "hojas": c("hojas"), "fotos": m.fotos.count, "versiones": m.versiones.count])
        }
    }

    /// Cada hoja, abierta a propósito, se cierra con un Esc: al azar se llega a cinco.
    private func cadaHojaConEsc(_ m: Modelo, _ w: NSWindow) async {
        guard let s = m.seleccion else { return exige(false, "azar: sin foto para las hojas") }
        let hojas: [(que: String, abrir: () -> Void)] = [
            ("exportar", { m.abrirHojaExportar() }), ("grupos", { m.copiarAjustes() }), ("recetas", { m.abrirHojaRecetas() }),
            ("versión", { m.hojaVersion = BorradorVersion(foto: s, modo: .nueva, texto: "Esc") }), ("máscara", { m.hojaMascara = BorradorMascara(id: -1, texto: "Esc") }),
            ("número", { m.hojaNumero = BorradorNumero(foto: s, carrete: -1, texto: "") }), ("carrete", { m.nuevoCarrete() }),
        ]
        for h in hojas {
            m.espacio = h.que == "carrete" ? .studio : .darkroom
            await finDeEvento("azar, hoja \(h.que)")
            h.abrir()
            guard await esperar(tope: 4, { w.attachedSheet != nil && m.hojaDelante }) != nil, let hoja = w.attachedSheet else {
                exige(false, "azar: la hoja \(h.que) no salió")
                continue
            }
            Self.pasaPor("hojas", h.que)
            flecha(53, hoja)
            if await esperar(tope: 3, { w.attachedSheet == nil && !m.hojaDelante }) == nil {
                exige(false, "azar: la hoja \(h.que) no se cierra con Esc")
                (m.hojaExportar, m.hojaRecetas, m.hojaVersion, m.hojaMascara, m.hojaNumero, m.hojaCarrete) = (nil, nil, nil, nil, nil, nil)
                m.cerrarHojaGrupos()
                _ = await esperar(tope: 3) { w.attachedSheet == nil }
            }
        }
        m.espacio = .darkroom
        await finDeEvento("azar, hojas")
    }

    /// Sale de lo que haya abierto, deja que acabe y compara lo que se ve con lo guardado. Falso si ya no tiene sentido seguir.
    private func enOrden(_ m: Modelo, _ w: NSWindow, _ b: BibliotecaMotor, _ donde: String) async -> Bool {
        for _ in 0..<6 where w.attachedSheet != nil || m.hojaDelante {
            if m.aviso != nil, let vale = botonVale() { vale.performClick(nil) } else { flecha(53, w.attachedSheet ?? w) }
            _ = await esperar(tope: 1) { w.attachedSheet == nil && !m.hojaDelante }
        }
        guard w.attachedSheet == nil, !m.hojaDelante else {
            exige(false, "\(donde): no se sale de la hoja con Esc")
            return false
        }
        for v in NSApp.windows where v.isVisible && v !== w && v.styleMask.contains(.titled) { v.close() }
        await finDeEvento(donde)
        if let r = raro(m) { exige(false, "\(donde): \(r)") }
        let ids = Set(m.fotos.map(\.id))
        guard let s = m.seleccion else { return exigeSinFotos(m, donde) }
        exige(ids.contains(s), "\(donde): la activa no existe")
        // Leído otra vez de la biblioteca; una foto sin tocar aún no tiene nada guardado, y se ve con el inicial.
        if await esperar(tope: 4, { !m.cargando && m.documento == (try? m.documentoDe(s)) }) == nil {
            let (visto, hay) = (json(m.documento), json(try? m.documentoDe(s)))
            let i = zip(visto, hay).enumerated().first { $1.0 != $1.1 }?.offset ?? min(visto.count, hay.count)
            exige(false, "\(donde): lo que se ve no es lo guardado (foto \(s), cargando \(m.cargando), pulsación \(m.pulsacion?.id ?? "-")): \(String(visto.dropFirst(max(0, i - 60)).prefix(120))) ≠ \(String(hay.dropFirst(max(0, i - 60)).prefix(120)))")
        }
        await miniaturasAlDia(donde, m, tope: 8)
        return true
    }

    /// Lo que no puede pasar en ningún momento, y se mira de un vistazo.
    private func raro(_ m: Modelo) -> String? {
        if [m.herramientaRecorte, m.herramientaRetocar, m.herramientaLineas].count(where: { $0 }) > 1 { return "dos herramientas a la vez" }
        let ids = Set(m.fotos.map(\.id))
        if !m.elegidas.isSubset(of: ids) { return "elegidas que no existen: \(m.elegidas.subtracting(ids).sorted())" }
        if let s = m.seleccion, !ids.contains(s) { return "la activa, \(s), no existe" }
        return nil
    }

    /// Las hojas que hay delante, por lo que son: sus botones de SwiftUI no dicen su nombre.
    private func hojas(_ m: Modelo) -> [String] {
        [("número", m.hojaNumero != nil), ("versión", m.hojaVersion != nil), ("máscara", m.hojaMascara != nil), ("exportar", m.hojaExportar != nil),
         ("recetas", m.hojaRecetas != nil), ("grupos", m.eligiendoGrupos), ("carrete", m.hojaCarrete != nil), ("aviso", m.aviso != nil),
         ("borrar versión", m.versionABorrar != nil), ("borrar carrete", m.carreteABorrar != nil), ("quitar", m.quitarPendiente != nil)].filter(\.1).map(\.0)
    }

    private func json(_ d: Documento?) -> String { d.map { String(describing: $0) } ?? "nada" }

    private func exigeSinFotos(_ m: Modelo, _ donde: String) -> Bool {
        exige(m.fotos.isEmpty || m.ordenVisible.isEmpty, "\(donde): hay \(m.fotos.count) fotos y ninguna activa")
        return true
    }

    /// Deshacer y rehacer todo, abrir la biblioteca otra vez, y que la app siga sirviendo.
    private func alAcabar(_ m: Modelo, _ b: BibliotecaMotor, _ semilla: UInt64) async {
        let donde = "azar, al acabar, semilla \(semilla)"
        let foto: () -> [Int64: [Int64: Documento]] = {
            var r: [Int64: [Int64: Documento]] = [:]
            for f in (try? b.fotos()) ?? [] { for v in (try? b.versiones(foto: f.id)) ?? [] { r[f.id, default: [:]][v.id] = try? b.documento(version: v.id) } }
            return r
        }
        let antes = foto()
        var pasos = 0
        Guion.traza("deshacer: activa \(m.activaPedida.map(String.init) ?? "ninguna"), \(m.versionActual.map { "versión \($0.id)" } ?? "sin versión")")
        while let u = undo, u.canUndo, pasos < 5000 {
            let (que, de) = (u.undoActionName, m.activaPedida)
            u.undo()
            pasos += 1
            if pasos % 20 == 0 { await finDeEvento("deshacer") }
            Guion.traza("deshacer \(pasos): «\(que)»\(m.activaPedida == de ? "" : ", activa \(m.activaPedida.map(String.init) ?? "ninguna")"), por rehacer \(u.canRedo ? "«\(u.redoActionName)»" : "nada")")
        }
        await finDeEvento("deshacer todo")
        while let u = undo, u.canRedo { Guion.traza("rehacer: «\(u.redoActionName)»"); u.redo() }
        await finDeEvento("rehacer todo")
        _ = await esperar(tope: 4) { foto() == antes }
        // Una foto que se quitó y se volvió a importar: rehacer «Quitar» la quita otra vez, que es lo que dice. Tiene que volver con lo suyo.
        let idas = Set(antes.keys).subtracting(((try? b.fotos()) ?? []).map(\.id))
        if !idas.isEmpty {
            Guion.traza("rehacer se llevó \(idas.sorted()): se devuelven")
            exige((try? b.devolver(fotos: idas.sorted())) != nil, "\(donde): las que quitó rehacer no vuelven")
        }
        let ahora = foto()
        if !idas.isEmpty { try? b.quitar(fotos: idas.sorted()) }
        // Si al deshacer una marca se cambia de foto, los pasos de la de antes se vacían (DT008) y rehacer no los trae. Lo que no puede
        // pasar es que se pierdan: siguen en su historial.
        func sigue(_ v: Int64, _ d: Documento) -> Bool {
            ((try? b.historial(version: v)) ?? []).contains { (try? b.documentoDelPaso(version: v, $0.seq)) == d }
        }
        let otras = Set(antes.keys).union(ahora.keys).filter { f in
            guard let a = antes[f], let h = ahora[f], Set(a.keys) == Set(h.keys) else { return true }
            return a.contains { v, d in h[v] != d && !sigue(v, d) }
        }
        exige(otras.isEmpty, "\(donde): deshacer y rehacer \(pasos) pasos no deja \(otras.count) fotos como estaban: " + otras.sorted().prefix(2).map { f in
            let v = Set((antes[f] ?? [:]).keys).union((ahora[f] ?? [:]).keys).first { antes[f]?[$0] != ahora[f]?[$0] } ?? 0
            let (a, b) = (json(antes[f]?[v]), json(ahora[f]?[v]))
            let i = zip(a, b).enumerated().first { $1.0 != $1.1 }?.offset ?? min(a.count, b.count)
            return "foto \(f), versión \(v): \(a.dropFirst(max(0, i - 50)).prefix(110)) ≠ \(b.dropFirst(max(0, i - 50)).prefix(110))"
        }.joined(separator: "; "))
        if let r = raro(m) { exige(false, "\(donde): \(r)") }
        let otra = Modelo(rutaBiblioteca: biblioteca)
        exige(Set(otra.fotos.map(\.id)) == Set(m.fotos.map(\.id)) && otra.problemaBiblioteca == nil, "\(donde): al abrir la biblioteca otra vez hay \(otra.fotos.count) fotos y no \(m.fotos.count)")
        guard let f = m.fotos.first else { return }
        m.quitarFiltro()
        m.espacio = .darkroom
        await m.pulsar(f.id, [])
        _ = await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil }
        if !m.esRevelado { m.pasarARevelado02() }
        for t in [\Modelo.herramientaRecorte, \.herramientaRetocar, \.herramientaLineas, \.verAntes] { m[keyPath: t] = false }
        guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { return exige(false, "\(donde): sin la exposición") }
        let vista = m.editada, doc = m.documento
        m.previsualizar(c, enseñado: (m.valorDocumento(c.id) ?? 0) > 0 ? -1 : 1)
        exige(await esperar(tope: 5) { m.editada !== vista } != nil && m.documento != doc, "\(donde): mover la exposición no cambia la foto")
        m.confirmar(doc, desde: m.documento, nombre: "como estaba")
        await finDeEvento("como estaba")
    }
}
