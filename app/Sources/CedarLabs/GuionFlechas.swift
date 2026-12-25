import AppKit
import CedarKit
import Vision

/// T046: los deslizadores con las flechas, con clics y teclas de verdad (`NSApp.sendEvent`). El criterio, en
/// `docs/PENDIENTES.md`.
extension Guion {
    private static let izq: UInt16 = 123, der: UInt16 = 124, abajo: UInt16 = 125, arriba: UInt16 = 126, esc: UInt16 = 53

    /// Una flecha (o Esc). `repeticiones`, las que manda macOS al mantenerla; se suelta al final.
    func flecha(_ k: UInt16, _ w: NSWindow, mayus: Bool = false, mods: NSEvent.ModifierFlags = [], repeticiones: Int = 0) {
        let c = [Self.izq: "\u{F702}", Self.der: "\u{F703}", Self.abajo: "\u{F701}", Self.arriba: "\u{F700}", Self.esc: "\u{1B}"][k] ?? ""
        var flags: NSEvent.ModifierFlags = k == Self.esc ? [] : [.numericPad, .function]
        if mayus { flags.insert(.shift) }
        flags.formUnion(mods)
        func manda(_ tipo: NSEvent.EventType, repetida: Bool) {
            if let e = NSEvent.keyEvent(with: tipo, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                                        windowNumber: w.windowNumber, context: nil, characters: c, charactersIgnoringModifiers: c,
                                        isARepeat: repetida, keyCode: k) { NSApp.sendEvent(e) }
        }
        manda(.keyDown, repetida: false)
        for _ in 0..<repeticiones { manda(.keyDown, repetida: true) }
        manda(.keyUp, repetida: false)
    }

    /// «Foto ▸ Siguiente» tal como está, sin abrir el menú (abrirlo lo pondría al día).
    private func menuSiguiente() -> NSMenuItem? {
        NSApp.mainMenu?.items.first { $0.title == "Foto" }?.submenu?.items.first { $0.title == "Siguiente" }
    }

    /// Para el fallo: quién se queda las teclas y cómo está la opción del menú que cambia de foto.
    private func quienRecibeLasTeclas(_ m: Modelo, _ w: NSWindow) -> String {
        let i = menuSiguiente()
        return "app activa \(NSApp.isActive), ventana clave \(NSApp.keyWindow === w), foco \(w.firstResponder.map { String(describing: type(of: $0)) } ?? "-"), hoja \(m.hojaDelante), "
            + "espacio \(m.espacio), recorte \(m.herramientaRecorte), menú \(i?.isEnabled ?? false) «\(i?.keyEquivalent.unicodeScalars.map { String($0.value, radix: 16) }.joined() ?? "-")» \(i?.keyEquivalentModifierMask.rawValue ?? 0)"
    }

    /// Un clic de verdad en un punto de la ventana. El «soltar» se encola antes: un deslizador sigue el ratón en su propio
    /// bucle hasta que le llega. Con otra app delante, macOS no deja activarse a ésta, y una ventana que no es la clave descarta
    /// el clic si la vista no quiere el primero (`acceptsFirstMouse`): un ratón de verdad la habría activado antes. Entonces se
    /// da a la vista que hay debajo (23-dic: con Safari delante, la lista de las muestras no se enteraba, siempre).
    func clic(_ p: NSPoint, _ w: NSWindow) {
        func evento(_ tipo: NSEvent.EventType) -> NSEvent? {
            NSEvent.mouseEvent(with: tipo, location: p, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseDown ? 1 : 0)
        }
        guard let baja = evento(.leftMouseDown), let sube = evento(.leftMouseUp) else { return }
        NSApp.postEvent(sube, atStart: false)
        if !w.isKeyWindow, let v = w.contentView?.superview?.hitTest(p), !v.acceptsFirstMouse(for: baja) {
            v.mouseDown(with: baja)
        } else {
            NSApp.sendEvent(baja)
        }
    }

    private func seVe(_ s: NSSlider?) -> Bool { s.map { $0.visibleRect.intersection($0.bounds).height > 4 } ?? false }

    private func deslizadoresVentana() -> [NSSlider] {
        controles().compactMap { $0 as? NSSlider }
            .sorted { $0.convert($0.bounds, to: nil).midY > $1.convert($1.bounds, to: nil).midY }
    }

    func flechasT046(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.revelado != nil && !m.secciones.isEmpty }
        guard m.revelado != nil, let w = ventanaApp, let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else {
            exige(false, "T046: sin ventana, sin revelado de 0.2 o sin «Exposición»"); return
        }
        var r: [String: Any] = [:]
        func anota(_ clave: String, _ bien: Bool, _ detalle: @autoclosure () -> String) {
            r[clave] = bien
            exige(bien, "T046, \(clave): \(detalle())")
        }
        let desplegadas = m.desplegadas, partida = m.documento
        m.desplegadas = Set(m.secciones.map(\.id))
        m.elegirControl(nil)
        await finDeEvento("T046, todo desplegado")
        _ = await esperar { self.deslizadoresVentana().count >= m.ajustablesVisibles.count }

        // (3) Sin ninguno elegido, → y ← cambian de foto, como siempre.
        var hojaCerrada = Date.distantPast
        func cambiaDeFoto(_ cuando: String) async {
            // Hacia donde haya otra: en el guion completo la digital queda la última de la tira, y → no tiene adónde ir.
            let orden = m.ordenStudio.map(\.id), sitio = orden.firstIndex(of: digital.id) ?? -1
            r["sitio_en_la_tira"] = [sitio + 1, orden.count]
            let menuAntes = menuSiguiente()?.isEnabled ?? false, desdeLaHoja = Date().timeIntervalSince(hojaCerrada)
            flecha(sitio + 1 < orden.count ? Self.der : Self.izq, w)
            let fue = await esperar(tope: 5) { m.seleccion != digital.id } != nil
            anota("foto_\(cuando)", fue && m.controlElegido == nil,
                  "no cambió de foto (la \(sitio + 1) de \(orden.count); elegido: \(m.controlElegido ?? "ninguno")); menú antes de la tecla \(menuAntes), \(Int(desdeLaHoja * 1000)) ms tras la hoja; \(self.quienRecibeLasTeclas(m, w))")
            m.elegirControl(c.id)
            await m.seleccionar(digital.id)
            anota("otra_foto_lo_suelta_\(cuando)", m.controlElegido == nil, "elegido \(m.controlElegido ?? "ninguno")")
            _ = await esperar { m.seleccion == digital.id && m.editada != nil && m.revelado != nil }
            m.desplegadas = Set(m.secciones.map(\.id))
            await finDeEvento("T046, de vuelta")
        }
        await cambiaDeFoto("sin_elegir")

        // Un clic en el nombre elige y no mueve nada; el de un deslizador, también elige.
        // SwiftUI deja en el NSSlider el valor normalizado y sin nombre: se encuentra por su sitio, de arriba abajo.
        // Cada vez de nuevo: SwiftUI rehace los deslizadores tras cambiar de foto, y uno guardado puede estar ya fuera de la
        // ventana (el mutante nulo cayó por eso el 22-dic).
        func expo() -> NSSlider? {
            let enLista = m.ajustablesVisibles, enVentana = deslizadoresVentana()
            guard enLista.count == enVentana.count, let i = enLista.firstIndex(of: c.id) else { return nil }
            return enVentana[i]
        }
        _ = await esperar(tope: 4) { expo() != nil }
        guard expo() != nil else {
            anota("clic", false, "\(m.ajustablesVisibles.count) controles en la lista y \(deslizadoresVentana().count) deslizadores en la ventana"); return
        }
        // El panel llega a su sitio con animación, y empieza tarde: quieto es 0,3 s seguidos en el mismo sitio.
        var fila = NSRect.zero, desde = Date()
        let quieto = await esperar(tope: 4) {
            guard let s = expo() else { return false }
            let ahora = s.convert(s.bounds, to: nil)
            if ahora != fila { (fila, desde) = (ahora, Date()) }
            if !seVe(s) { s.scrollToVisible(s.bounds.insetBy(dx: 0, dy: -60)) }
            return seVe(s) && Date().timeIntervalSince(desde) > 0.3
        }
        exige(quieto != nil, "T046: «Exposición» no se queda quieta a la vista: \(fila)")
        clic(NSPoint(x: fila.minX + 24, y: fila.maxY + 9), w)
        await finDeEvento("T046, clic en el nombre")
        anota("clic_en_el_nombre", m.controlElegido == c.id && m.documento == partida, "elegido \(m.controlElegido ?? "ninguno"), fila \(fila)")
        await capturar("46_elegido")
        flecha(Self.esc, w)
        anota("esc", m.controlElegido == nil, "elegido \(m.controlElegido ?? "ninguno")")
        if let s = expo() { fila = s.convert(s.bounds, to: nil) }
        clic(NSPoint(x: fila.midX, y: fila.midY), w)
        await finDeEvento("T046, clic en el pomo")
        anota("clic_en_el_pomo", m.controlElegido == c.id, "elegido \(m.controlElegido ?? "ninguno")")
        anota("a_todo_el_ancho", fila.width > 200, "el deslizador mide \(fila.width) puntos")
        while m.documento != partida, m.undoManager?.canUndo == true { m.undoManager?.undo() }
        m.elegirControl(c.id)

        // (1) y (2): un paso, diez con ⇧, una tecla mantenida; y cada pulsación, un paso de deshacer.
        func valor() -> Double { m.enseñado(c) }
        func casi(_ a: Double, _ b: Double) -> Bool { abs(a - b) < 1e-9 }
        let v0 = valor()
        func pulsa(_ clave: String, _ k: UInt16, mayus: Bool = false, repeticiones: Int = 0, espera: Double) async {
            let antes = m.documento, v = valor()
            flecha(k, w, mayus: mayus, repeticiones: repeticiones)
            let despues = m.documento, nuevo = valor()
            await finDeEvento("T046 \(clave)")
            let foto = m.seleccion == digital.id
            m.undoManager?.undo()
            let vuelta = m.documento == antes
            m.undoManager?.redo()
            anota(clave, casi(nuevo - v, espera) && foto && vuelta && m.documento == despues,
                  "\(v) → \(nuevo) (esperaba \(espera)); la misma foto \(foto); un deshacer lo devuelve \(vuelta)")
        }
        await pulsa("un_paso", Self.der, espera: 0.01)
        await pulsa("diez_con_mayusculas", Self.der, mayus: true, espera: 0.10)
        await pulsa("atras", Self.izq, espera: -0.01)
        await pulsa("mantenida", Self.der, repeticiones: 7, espera: 0.08)
        let guardado = try? BibliotecaMotor(ruta: biblioteca).documento(foto: digital.id)
        anota("se_guarda", (guardado ?? nil) == m.documento, "lo guardado no es lo que se ve")
        let enTope = m.documento
        m.previsualizar(c, enseñado: c.max)
        m.confirmar(c, desde: enTope)
        await finDeEvento("T046, al máximo")
        let alMaximo = m.documento
        flecha(Self.der, w)
        await finDeEvento("T046, pasado el máximo")
        m.undoManager?.undo()
        anota("tope_del_rango", casi(m.enseñado(c), v0 + 0.18) && alMaximo != enTope, "tras → en el máximo y un deshacer: \(valor())")

        // (5) y (6): ↓ y ↑ por todos los que se ven, sin volver a evaluar ningún deslizador, y siempre a la vista.
        let lista = m.ajustablesVisibles
        m.elegirControl(lista.first)
        await finDeEvento("T046, el primero")
        let cuerpos = MedidaVistas.cuerposDeslizador
        for _ in 0..<(lista.count + 2) { flecha(Self.abajo, w) }
        await finDeEvento("T046, el último")
        // SwiftUI pone al día las vistas después del evento: contar antes daba 0 también con el defecto (un mutante vivo).
        try? await Task.sleep(for: .milliseconds(300))
        let evaluados = MedidaVistas.cuerposDeslizador - cuerpos
        anota("abajo_hasta_el_final", m.controlElegido == lista.last && lista.count > 60, "\(lista.count) controles; elegido \(m.controlElegido ?? "-"), el último \(lista.last ?? "-")")
        let ultimoVisto = await esperar(tope: 3) { self.seVe(self.deslizadoresVentana().last) } != nil
        anota("a_la_vista_abajo", ultimoVisto, "el último deslizador no se ve")
        for _ in 0..<(lista.count + 2) { flecha(Self.arriba, w) }
        await finDeEvento("T046, vuelta al primero")
        let primeroVisto = await esperar(tope: 3) { self.seVe(self.deslizadoresVentana().first) } != nil
        anota("a_la_vista_arriba", m.controlElegido == lista.first && primeroVisto, "elegido \(m.controlElegido ?? "-"), se ve \(primeroVisto)")
        anota("no_reevalua", evaluados <= 2, "\(evaluados) deslizadores vueltos a evaluar en \(lista.count + 2) pulsaciones de ↓")
        r["deslizadores_evaluados"] = evaluados
        r["controles"] = lista.count

        // (1) también en la cantidad del preset y en el ángulo del recorte.
        m.aplicarPreset("cl.tri-x")
        await finDeEvento("T046, preset")
        m.elegirControl(Modelo.idCantidad)
        flecha(Self.der, w, mayus: true, repeticiones: 1)
        flecha(Self.izq, w)
        await finDeEvento("T046, cantidad")
        let cantidad = m.presetVigente?.cantidad
        anota("cantidad", cantidad == 119, "\(cantidad.map { "\($0)" } ?? "sin preset") %, y son 119")
        m.elegirControl(Modelo.idAngulo)
        flecha(Self.der, w)
        await finDeEvento("T046, ángulo, un paso")
        // T057: el rótulo, entero y en una línea. Partido en tres («Án-gu-lo», 22-dic), no se lee la palabra.
        // Vision se deja la tilde de la Á según el día (25-dic: se ve entera en la captura): aquí se juzga si la palabra va seguida.
        let rotulo = await esperar(tope: 3) { self.leido(w.contentView).contains { $0.texto.folding(options: .diacriticInsensitive, locale: nil).hasPrefix("Angulo") } } != nil
        anota("rotulo_angulo", rotulo, "el rótulo del ángulo no se lee entero: \(leido(w.contentView).map(\.texto).suffix(30))")
        flecha(Self.der, w, mayus: true)
        await finDeEvento("T046, ángulo")
        let angulo = m.vistaRecorte?.angulo ?? .nan
        m.undoManager?.undo()
        anota("angulo", casi(angulo, 1.1) && casi(m.vistaRecorte?.angulo ?? .nan, 0.1), "\(angulo)°, y tras un deshacer \(m.vistaRecorte?.angulo ?? .nan)°")

        // (4) Con una hoja delante o escribiendo en un campo, las flechas no son suyas.
        m.elegirControl(c.id)
        let conHoja = m.documento
        m.abrirHojaExportar()
        let hoja = await esperar(tope: 5) { w.attachedSheet != nil } != nil
        flecha(Self.der, w)
        if let s = w.attachedSheet { flecha(Self.der, s) }
        anota("con_una_hoja", hoja && m.documento == conHoja && m.seleccion == digital.id, "hoja \(hoja), documento igual \(m.documento == conHoja)")
        // Mirar el menú «Foto» con la hoja delante lo deja desactivado; al cerrarla tiene que volver sin que nadie lo abra.
        let conHojaMenu = activaEnMenus(["Foto", "Siguiente"])
        m.hojaExportar = nil
        hojaCerrada = Date()
        _ = await esperar(tope: 5) { w.attachedSheet == nil }
        // SwiftUI lo repone al acabar de cerrar la hoja, ~0,1 s después de que desaparezca (medido).
        let vuelto = await esperar(tope: 1) { self.menuSiguiente()?.isEnabled == true } != nil
        anota("menu_tras_la_hoja", conHojaMenu == false && vuelto, "con la hoja, «Siguiente» activa: \(conHojaMenu.map(String.init) ?? "-"); al cerrarla, en 1 s: \(vuelto)")
        let campo = NSTextView(frame: NSRect(x: 0, y: 0, width: 80, height: 20))
        w.contentView?.addSubview(campo)
        let foco = w.makeFirstResponder(campo)
        flecha(Self.der, w)
        anota("en_un_campo", foco && m.documento == conHoja, "foco \(foco), documento igual \(m.documento == conHoja)")
        w.makeFirstResponder(nil)
        campo.removeFromSuperview()

        // (3) Un clic en la foto lo suelta, y las flechas vuelven a cambiar de foto.
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        m.elegirControl(c.id)
        if let l = lienzo() { clic(l.convert(NSPoint(x: l.visibleRect.midX, y: l.visibleRect.midY), to: nil), w) }
        anota("clic_en_la_foto", m.controlElegido == nil, "elegido \(m.controlElegido ?? "ninguno")")
        while m.documento != partida, m.undoManager?.canUndo == true { m.undoManager?.undo() }
        await cambiaDeFoto("tras_soltarlo")
        m.desplegadas = desplegadas
        await finDeEvento("T046, fin")
        paso("flechas_t046", r)
    }

    /// Espera a que un control del inspector lleve 300 ms siendo el mismo y activo, y devuelve cuántos ms pasaron hasta que lo
    /// fue (-1 si no, en 3 s). Tras cambiar de foto, SwiftUI lo desactiva y lo rehace hasta ~0,1 s después de que el modelo esté
    /// listo: abierto en ese hueco, el menú es el que se está retirando (3 pasadas de 12, el 22-dic).
    func asentado(_ control: () -> NSControl?) async -> Int {
        let t0 = Date()
        var ultimo: NSControl?, desde = t0
        while Date().timeIntervalSince(t0) < 3 {
            let c = control()
            if c == nil || c !== ultimo || c?.isEnabled != true { (ultimo, desde) = (c, Date()) }
            if Date().timeIntervalSince(desde) >= 0.3 { return Int(desde.timeIntervalSince(t0) * 1000) }
            try? await Task.sleep(for: .milliseconds(5))
        }
        return -1
    }

    /// T049: la proporción de *El faro*, por el menú del inspector. Un paso de deshacer, y el menú dice cuál es.
    func proporcionesT049(_ m: Modelo) async {
        func menuProporcion() -> NSPopUpButton? { controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title.hasPrefix("Proporción:") } }
        let asentado = await asentado { menuProporcion() }
        let antes = m.documento
        let elector = menuProporcion().map { ElectorMenu($0, "1,19 : 1 (El faro)") }
        let elegida = elector?.abrirYElegir() ?? false
        await finDeEvento("T049, proporción")
        let r = m.vistaRecorte?.recortado ?? [0, 1]
        let titulo = await esperar(tope: 3) { menuProporcion()?.title == "Proporción: 1,19 : 1 (El faro)" } != nil
        let grupos = Set(elector?.vistas ?? []).isSuperset(of: ["Libre", "Foto, papel y pantalla", "A4", "Cine y panorámica", "65 × 24 (XPan)"])
        exige(elegida && abs(r[0] / r[1] - 1.19) < 0.01, "T049: elegida \(elegida), recortado \(r); \(elector?.traza ?? "sin menú")")
        exige(titulo && grupos, "T049: el menú se llama «\(menuProporcion()?.title ?? "-")» y tiene \(elector?.vistas ?? [])")
        await capturar("49_el_faro")
        m.undoManager?.undo()
        exige(m.documento == antes, "T049: un deshacer no quita la proporción")
        await recetasT050(m)
        await presetsT047(m)
        paso("proporciones_t049", ["menu_asentado_ms": asentado, "elegida": elegida, "titulo": titulo, "grupos": grupos, "recortado": r, "opciones": elector?.vistas.count ?? 0])
    }

    /// El texto que se ve en una vista, leído de sus píxeles (Vision, en el Mac): SwiftUI no deja sus textos al alcance.
    func leido(_ v: NSView?) -> [(texto: String, caja: NSRect)] {
        guard let v, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return [] }
        v.cacheDisplay(in: v.bounds, to: rep)
        guard let img = rep.cgImage else { return [] }
        let p = VNRecognizeTextRequest()
        p.recognitionLevel = .accurate
        p.usesLanguageCorrection = false
        p.recognitionLanguages = ["es-ES", "en-US"]
        try? VNImageRequestHandler(cgImage: img).perform([p])
        // Vision mide de 0 a 1 desde abajo; la vista puede contar desde arriba.
        return (p.results ?? []).compactMap { r in
            guard let t = r.topCandidates(1).first?.string else { return nil }
            let c = r.boundingBox, b = v.bounds
            return (t, NSRect(x: b.minX + c.minX * b.width, y: b.minY + (v.isFlipped ? 1 - c.maxY : c.minY) * b.height, width: c.width * b.width, height: c.height * b.height))
        }
    }

    /// Si en ese trozo de la vista hay algo pintado sobre el fondo. Vision no lee un «0» suelto: de él sólo se comprueba esto.
    private func hayTinta(_ v: NSView, _ z: NSRect) -> Bool {
        guard let rep = v.bitmapImageRepForCachingDisplay(in: z) else { return false }
        v.cacheDisplay(in: z, to: rep)
        var luz: [CGFloat] = []
        for y in 0..<rep.pixelsHigh { for x in 0..<rep.pixelsWide { luz.append(rep.colorAt(x: x, y: y)?.brightnessComponent ?? 0) } }
        guard let lo = luz.min(), let hi = luz.max() else { return false }
        return hi - lo > 0.3
    }

    /// T050: el apartado de recetas de Fujifilm, por su menú y su botón. F1: aplicarla es aplicar su preset, en un paso de
    /// deshacer; F3: la ficha entera está a la vista con la foto delante; F4: dice que está sin probar.
    func recetasT050(_ m: Modelo) async {
        await recetaT050(m, "Eggers", id: "eggers", paso: "recetas_t050")
        await recetaT050(m, "Wes Anderson", id: "wes-anderson", paso: "receta_wes_t051")
    }

    private func recetaT050(_ m: Modelo, _ nombre: String, id: String, paso nombrePaso: String) async {
        func menuRecetas() -> NSPopUpButton? {
            controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title.hasPrefix("Elegir una receta") || $0.title.hasPrefix("Receta: ") }
        }
        _ = await asentado { menuRecetas() }
        let antes = m.documento
        let elector = menuRecetas().map { ElectorMenu($0, nombre) }
        let elegida = elector?.abrirYElegir() ?? false
        await finDeEvento("T050, receta")
        let titulo = await esperar(tope: 3) { menuRecetas()?.title == "Receta: \(nombre)" } != nil
        exige(elegida && titulo && m.recetaCamara?.id == "fuji.\(id)", "T050, \(nombre): elegida \(elegida), el menú es «\(menuRecetas()?.title ?? "-")»; \(elector?.traza ?? "sin menú")")
        exige(m.documento == antes, "T050, \(nombre): mirar una receta cambió la foto")
        guard let r = m.recetaCamara, let ancla = menuRecetas(), let sv = ancla.enclosingScrollView, let doc = sv.documentView else {
            exige(false, "T050: el menú de recetas no está en el inspector")
            return
        }
        // La ficha se lee en la pantalla, no en el modelo: su menú arriba del todo, y el texto que quede a la vista.
        let y = ancla.convert(ancla.bounds, to: doc).minY
        sv.contentView.scroll(to: NSPoint(x: 0, y: max(0, min(y - 20, doc.bounds.height - sv.contentView.bounds.height))))
        sv.reflectScrolledClipView(sv.contentView)
        try? await Task.sleep(for: .milliseconds(400))
        let leidos = leido(sv), vistos = leidos.map(\.texto)
        func plano(_ s: String) -> String { s.lowercased().filter { !$0.isWhitespace }.replacingOccurrences(of: "−", with: "-").replacingOccurrences(of: "–", with: "-") }
        let texto = plano(vistos.joined(separator: "|"))
        // Cada línea, con su menú y su valor en la misma fila: buscados sueltos, «claridad» salía de una nota y no faltaba nunca.
        let faltan = r.ajustes.filter { a in
            guard let menu = leidos.first(where: { plano($0.texto) == plano(a.menu) })?.caja else { return true }
            // la mitad derecha de su fila: ahí va el valor, y nada más
            let valor = NSRect(x: sv.bounds.maxX - 60, y: menu.midY - 24, width: 45, height: 30)
            if a.valor == "0" { return !hayTinta(sv, valor) || !texto.contains(plano(a.nombre)) }
            return !leidos.contains { plano($0.texto) == plano(a.valor) && abs($0.caja.midY - menu.midY) < 30 && $0.caja.minX > menu.minX }
                || !texto.contains(plano(a.nombre))
        }.map(\.menu)
        let sinProbar = texto.contains(plano("Sin probar en la cámara"))
        exige(faltan.isEmpty && sinProbar, "T050, \(nombre): en la ficha faltan \(faltan); sin probar \(sinProbar); se lee \(vistos)")
        // El botón no es un `NSButton` (SwiftUI lo pinta él): un clic de verdad donde se lee su nombre.
        guard let caja = leidos.first(where: { $0.texto == "Aplicar a la foto" })?.caja else {
            exige(false, "T050: no se ve el botón «Aplicar a la foto»: \(vistos)")
            return
        }
        guard let w = sv.window else { return }
        // Un segundo de calma: recién leída la ficha se perdía uno de cada tres clics, y así ninguno de 46. No es la receta, ni el
        // foco, ni lo que dura el clic, ni un refresco del inspector, ni el desplazamiento: la causa está sin encontrar (T053).
        try? await Task.sleep(for: .seconds(1))
        clic(sv.convert(NSPoint(x: caja.midX, y: caja.midY), to: nil), w)
        let igual = await esperar(tope: 3) { m.documento != antes } != nil
        let esperado = try? m.presetAplicado?.antes.conPreset("cl.\(id)", cantidad: 100)
        exige(igual && esperado.map { m.documento == .proceso2($0) } == true && m.presetVigente?.nombre == nombre, "T050, \(nombre): aplicarla no deja lo que deja su preset (cambió \(igual); preset vigente \(m.presetVigente?.nombre ?? "ninguno"); clic en \(caja); app activa \(NSApp.isActive); ventana clave \(w.isKeyWindow))")
        await capturar("50_receta_\(id)")
        m.undoManager?.undo()
        exige(m.documento == antes, "T050, \(nombre): un deshacer no quita la receta")
        m.recetaCamara = nil
        paso(nombrePaso, ["elegida": elegida, "titulo": titulo, "lineas": r.ajustes.count - faltan.count, "sin_probar": sinProbar, "aplicada": igual])
    }

    /// T047, L8: un preset de Lightroom se importa, sale en «Aplicar un preset» con su grupo, se aplica, se le baja la cantidad,
    /// se deshace; y lo de la foto se exporta a un fichero que se vuelve a leer igual. Lo que no se lleva sale en el aviso.
    func presetsT047(_ m: Modelo) async {
        let origen = dir.appendingPathComponent("lightroom/Pack de prueba", isDirectory: true)
        let campos = """
        <x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:ProcessVersion="11.0" crs:Contrast2012="+40" crs:Exposure2012="+0.50"
        crs:SplitToningShadowHue="220" crs:SplitToningShadowSaturation="25" crs:LensProfileEnable="1"><crs:Name><rdf:Alt>
        <rdf:li xml:lang="x-default">Azul de prueba</rdf:li></rdf:Alt></crs:Name></rdf:Description></rdf:RDF></x:xmpmeta>
        """
        do {
            try FileManager.default.createDirectory(at: origen, withIntermediateDirectories: true)
            try Data(campos.utf8).write(to: origen.appendingPathComponent("azul.xmp"))
        } catch { exige(false, "T047: \(error)"); return }
        await m.importarPresets([origen])
        let dicho = m.avisoVisible?.texto ?? ""
        exige(m.presetsImportados.map(\.nombre) == ["Azul de prueba"] && dicho.contains("Importado «Azul de prueba»") && dicho.contains("Corrección con el perfil del objetivo"),
              "T047: importado \(m.presetsImportados.map(\.nombre)), el aviso dice «\(dicho)»")
        await cerrarAviso(m)
        func popPresets() -> NSPopUpButton? { controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title == "Aplicar un preset" } }
        _ = await asentado { popPresets() }
        let antes = m.documento
        let elector = popPresets().map { ElectorMenu($0, ruta: ["Pack de prueba", "Azul de prueba"]) }
        let elegido = elector?.abrirYElegir() ?? false
        await finDeEvento("T047, preset")
        let aplicado = await esperar(tope: 3) { m.documento != antes && m.presetVigente?.nombre == "Azul de prueba" } != nil
        exige(elegido && aplicado, "T047: por el menú \(elegido), aplicado \(aplicado); \(elector?.traza ?? "sin menú")")
        guard let r = m.revelado, let p = m.presetVigente, let ajustes = p.ajustes else { exige(false, "T047: no hay preset que ajustar"); return }
        await capturar("47_preset_lightroom")
        let alCien = m.documento
        m.previsualizarCantidad(50)
        m.confirmarCantidad(desde: alCien)
        let mitad = (try? p.antes.conAjustes(ajustes, cantidad: 50)).map { m.documento == .proceso2($0) } ?? false
        exige(mitad && m.documento != alCien, "T047: al 50 % no queda lo que el motor compone")
        // exportar lo de la foto y volver a leerlo, ya con todo puesto
        m.undoManager?.undo()
        exige(m.documento == alCien, "T047: deshacer la cantidad no vuelve al 100 %")
        let fichero = dir.appendingPathComponent("lightroom/De la foto.xmp")
        m.exportarPreset(.revelado(r), a: fichero)
        let exportado = m.avisoVisible?.texto ?? ""
        exige(exportado.hasPrefix("Exportado «De la foto»") && FileManager.default.fileExists(atPath: fichero.path), "T047: al exportar dice «\(exportado)»")
        await cerrarAviso(m)
        await m.importarPresets([fichero])
        await cerrarAviso(m)
        let vuelta = m.presetsImportados.first { $0.nombre == "De la foto" }
        // la exposición y el contraste de la foto, tal cual, en lo releído
        let igual = vuelta.map { v in ["light.exposure", "light.contrast"].allSatisfy { id in (try? p.antes.conAjustes(v.ajustes, cantidad: 100).valor(id)) == (try? r.valor(id)) } } ?? false
        exige(igual && vuelta?.grupo == "CedarLabs" && vuelta?.perdido == [], "T047: lo exportado no vuelve igual: \(String(describing: vuelta))")
        m.undoManager?.undo()
        exige(m.documento == antes, "T047: un deshacer no quita el preset")
        paso("presets_t047", ["elegido": elegido, "aplicado": aplicado, "mitad": mitad, "vuelta": igual, "importados": m.presetsImportados.count])
    }
}
