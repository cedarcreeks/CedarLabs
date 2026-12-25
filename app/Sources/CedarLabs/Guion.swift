import AppKit
import CedarKit
import SwiftUI

/// La app conducida de punta a punta, para verificarla sin manos (`scripts/verificar_app.sh`): importa, revela, mide,
/// compara, deshace, exporta, cambia de espacio, captura cada paso y escribe `informe.json`. Sale 0 si todo cuadra.
/// Se activa con `--guion DIR --lista FICHERO` (FICHERO: una ruta por línea); usa una biblioteca propia en DIR, nunca la
/// de la persona. Sólo pares `--clave valor`: un argumento suelto, AppKit lo toma por un documento que abrir al arrancar y
/// SwiftUI no abre la ventana (medido el 15-dic, también en una app mínima: 0 ventanas de 3 con `x nada`, 3 de 3 sin él).
@MainActor
final class Guion {
    let dir: URL
    let ficheros: [URL]
    var biblioteca: String { dir.appendingPathComponent("biblioteca.sqlite").path }
    /// `--pausa 1`: al acabar, crea DIR/en_pausa y espera a DIR/seguir antes de salir (para pasar `leaks`).
    var pausa = false
    /// La foto de 12 MP con que se mide A8 (I13.6, F1), aparte de la lista: importarla con las demás cambiaría las cuentas
    /// de fotos de los pasos de Studio.
    var grande: URL?
    private var pasos: [[String: Any]] = []
    /// E6: cuántas miniaturas se compararon tras cada paso.
    private var miniaturasComparadas: [String: Int] = [:]
    /// Tras el primer fallo de E6 el guion ya está rojo: no se espera más a las miniaturas, para que un fallo que se repite en
    /// cada paso no lleve el guion más allá de su tope y se pierda el mensaje (dos mutantes cayeron así el 18-dic).
    private var miniaturasFalladas = false
    private var fallos: [String] = []

    static let identificadorDePruebas = "com.cedarcreeks.CedarLabs.pruebas"

    static let activo: Guion? = {
        let a = CommandLine.arguments
        guard let i = a.firstIndex(of: "--guion"), a.count > i + 1 else { return nil }
        // Con los ajustes de la app instalada no se ensaya nada (T102): el 25-dic lo hizo una copia vieja de `verificar_app.sh`.
        guard Bundle.main.bundleIdentifier == identificadorDePruebas else {
            FileHandle.standardError.write(Data("guion: esta app comparte los ajustes con la instalada (\(Bundle.main.bundleIdentifier ?? "sin identificador")); empaquétala con CEDAR_PRUEBAS=1\n".utf8))
            exit(3)
        }
        let dir = URL(fileURLWithPath: a[i + 1])
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var ficheros: [URL] = []
        let pausa = a.contains("--pausa")
        if let j = a.firstIndex(of: "--lista"), a.count > j + 1, let t = try? String(contentsOfFile: a[j + 1], encoding: .utf8) {
            ficheros = t.split(separator: "\n").map { URL(fileURLWithPath: String($0)) }
        }
        let g = Guion(dir: dir, ficheros: ficheros)
        g.pausa = pausa
        if let j = a.firstIndex(of: "--grande"), a.count > j + 1 { g.grande = URL(fileURLWithPath: a[j + 1]) }
        return g
    }()

    init(dir: URL, ficheros: [URL]) { self.dir = dir; self.ficheros = ficheros }

    /// Con el guion activo, deja rastro en stderr de cada frontera (arranque, ventana, pasos): si se para, se ve dónde.
    /// Segundos desde que arrancó el proceso (`kinfo_proc`), para fechar lo que el guion mide (T036).
    nonisolated static func segundosDesdeArranque() -> Double {
        var info = kinfo_proc()
        var tam = MemoryLayout<kinfo_proc>.stride
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&mib, 4, &info, &tam, nil, 0) == 0 else { return -1 }
        let t = info.kp_proc.p_un.__p_starttime
        return Date().timeIntervalSince1970 - (Double(t.tv_sec) + Double(t.tv_usec) / 1e6)
    }

    nonisolated static func traza(_ s: String) {
        guard CommandLine.arguments.contains("--guion") else { return }
        FileHandle.standardError.write(Data("[guion \(String(format: "%.3f", ProcessInfo.processInfo.systemUptime))] \(s)\n".utf8))
    }

    func exige(_ c: Bool, _ m: String) { if !c { fallos.append(m) } }
    func paso(_ nombre: String, _ datos: [String: Any] = [:]) {
        Guion.traza("paso \(nombre)")
        var d = datos
        d["paso"] = nombre
        pasos.append(d)
    }

    /// Espera a que una condición se cumpla, con tope; devuelve los segundos que tardó o nil si venció el tope.
    func esperar(tope: Double = 20, _ cond: () -> Bool) async -> Double? {
        let t0 = Date()
        while !cond() {
            if Date().timeIntervalSince(t0) > tope { return nil }
            try? await Task.sleep(for: .milliseconds(5))
        }
        return Date().timeIntervalSince(t0)
    }

    /// El deshacer de AppKit agrupa todo lo registrado durante un evento y cierra el grupo al acabarlo; un usuario genera
    /// un evento por gesto (soltar un deslizador, un clic). El guion no tiene eventos: sin esto, dos pasos seguidos
    /// quedan en un grupo y un ⌘Z deshace los dos (medido el 15-dic: nivel de grupo 1 durante 1,6 s). Publica un evento
    /// real y espera a que AppKit cierre el grupo.
    func finDeEvento(_ paso: String) async {
        guard let um = undo else { exige(false, "sin gestor de deshacer en \(paso)"); return }
        let e = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0,
                                   windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0)!
        NSApp.postEvent(e, atStart: false)
        exige(await esperar(tope: 2) { um.groupingLevel == 0 } != nil, "el grupo de deshacer de «\(paso)» no se cerró")
    }
    /// Espera a que la cola principal haga lo que ya tiene pedido. `finDeEvento` no lo hace si no hay un paso de deshacer abierto.
    func turnoDeLaCola() async { await withCheckedContinuation { c in DispatchQueue.main.async { c.resume() } } }

    var undo: UndoManager? { modelo?.undoManager }
    private weak var modelo: Modelo?

    /// La ventana de la app: la primera visible que no es una hoja (el orden de `NSApp.windows` no es fijo, y con una
    /// hoja abierta la primera visible puede ser ella).
    var ventanaApp: NSWindow? { NSApp.windows.first { $0.isVisible && !$0.isSheet } }

    /// Los controles de AppKit de la ventana de la app (I13.2, D4): así el guion mira que un control está en la interfaz, y no
    /// sólo en el modelo. Por las vistas y no por la accesibilidad: sin un cliente como VoiceOver, SwiftUI no monta su árbol de
    /// accesibilidad, y sus etiquetas no llegan a los controles de AppKit (medido el 17-dic: ninguna de las dos se encontraba).
    func controles() -> [NSControl] {
        var pila: [NSView] = ventanaApp?.contentView.map { [$0] } ?? [], out: [NSControl] = []
        while let v = pila.popLast() {
            if let c = v as? NSControl { out.append(c) }
            pila.append(contentsOf: v.subviews)
        }
        return out
    }

    /// Cuántos deslizadores enseña la ventana.
    private var deslizadores: Int { controles().filter { $0 is NSSlider }.count }

    /// El lienzo del visor (el que dibuja la foto), por las vistas de la ventana.
    func lienzo() -> LienzoVisor? {
        var pila: [NSView] = ventanaApp?.contentView.map { [$0] } ?? []
        while let v = pila.popLast() {
            if let l = v as? LienzoVisor {
                SinMirar.zonas(l)
                return l
            }
            pila.append(contentsOf: v.subviews)
        }
        return nil
    }

    /// Un clic de verdad en el visor, en (`x`, `y`) de 0 a 1 desde arriba a la izquierda de la foto (D7): los eventos de
    /// pulsar y soltar van a la ventana, que los entrega a la vista que haya debajo. Si no puede (el punto no está a la vista,
    /// o encima del lienzo hay otra vista), no pulsa y dice por qué; si pulsa, `nil`.
    func clicEnVisor(_ x: Double, _ y: Double, recibido: () -> Bool) -> String? {
        guard let w = ventanaApp, let l = lienzo() else { return "sin ventana o sin lienzo" }
        let punto = NSPoint(x: x * l.bounds.width, y: y * l.bounds.height)
        guard l.visibleRect.contains(punto) else { return "\(punto) fuera de lo visible \(l.visibleRect)" }
        let enVentana = l.convert(punto, to: nil)
        if let encima = w.contentView?.hitTest(enVentana), encima !== l {
            return "encima del lienzo, en \(punto) (ventana \(enVentana)), está \(type(of: encima)); lienzo \(l.bounds)"
        }
        for tipo in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            guard let e = NSEvent.mouseEvent(with: tipo, location: enVentana, modifierFlags: [],
                                             timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                             context: nil, eventNumber: 0, clickCount: 1,
                                             pressure: tipo == .leftMouseDown ? 1 : 0) else { return "sin evento" }
            w.sendEvent(e)
        }
        if recibido() { return nil }
        let marco = w.contentView?.superview?.hitTest(enVentana)
        return "tras el clic, el cuentagotas sigue armado (o el lienzo no recibió el clic, o no lo apagó): clave \(w.isKeyWindow), app activa \(NSApp.isActive), en el marco \(marco.map { "\(type(of: $0))" } ?? "nada"), mueve la ventana \(l.mouseDownCanMoveWindow), ventana movible por el fondo \(w.isMovableByWindowBackground), punto \(punto), ventana \(enVentana), lienzo \(l.bounds), visible \(l.visibleRect)"
    }

    /// Si la ventana enseña un menú desplegable con ese título.
    func menu(_ titulo: String) -> Bool { controles().contains { ($0 as? NSPopUpButton)?.title == titulo } }

    /// Los controles de AppKit de una ventana cualquiera (la hoja abierta, por ejemplo).
    func controlesDe(_ w: NSWindow?) -> [NSControl] {
        var pila: [NSView] = w?.contentView.map { [$0] } ?? [], out: [NSControl] = []
        while let v = pila.popLast() {
            if let c = v as? NSControl { out.append(c) }
            pila.append(contentsOf: v.subviews)
        }
        return out
    }

    /// Los campos de texto editables de la hoja abierta, de arriba abajo (I13.3, E1) y, a la misma altura, de izquierda a derecha.
    func camposHoja() -> [NSTextField] {
        controlesDe(ventanaApp?.attachedSheet).compactMap { $0 as? NSTextField }.filter(\.isEditable)
            .sorted {
                let a = $0.convert($0.bounds, to: nil), b = $1.convert($1.bounds, to: nil)
                return abs(a.maxY - b.maxY) < 1 ? a.minX < b.minX : a.maxY > b.maxY
            }
    }

    /// Escribe en un campo como el teclado: lo hace el primero de su ventana y escribe en su editor, en lugar de lo que
    /// tuviera. Así el texto pasa por el mismo camino que al teclear (el delegado del campo y el enlace de SwiftUI).
    func teclear(_ campo: NSTextField, _ texto: String) -> Bool {
        guard let w = campo.window, w.makeFirstResponder(campo), let ed = campo.currentEditor() as? NSTextView else { return false }
        ed.selectAll(nil)
        ed.insertText(texto, replacementRange: ed.selectedRange())
        return true
    }

    /// Pone al día un menú de la barra como al abrirlo: SwiftUI rellena y activa sus opciones cuando su delegado sabe que se
    /// abre, no con `update()` (medido el 18-dic: un submenú dinámico salía vacío y las opciones, con el estado de antes).
    func abrirMenu(_ m: NSMenu) {
        m.delegate?.menuNeedsUpdate?(m)
        m.delegate?.menuWillOpen?(m)
        m.update()
    }

    func cerrarMenu(_ m: NSMenu) { m.delegate?.menuDidClose?(m) }

    /// Elige una opción de la barra de menús por su ruta de títulos («Foto», «Mover al carrete», «Rollo 1»), como el ratón:
    /// valida el menú (lo que haría abrirlo) y, si la opción está activa, la ejecuta. Devuelve si la ejecutó.
    func elegirEnMenus(_ ruta: [String]) -> Bool {
        var menu = NSApp.mainMenu, abiertos: [NSMenu] = []
        defer { abiertos.reversed().forEach(cerrarMenu) }
        for (k, titulo) in ruta.enumerated() {
            guard let m = menu else { return false }
            if k > 0 { abrirMenu(m); abiertos.append(m) }
            guard let i = m.items.firstIndex(where: { $0.title == titulo }) else { return false }
            if k == ruta.count - 1 {
                guard m.items[i].isEnabled else { return false }
                m.performActionForItem(at: i)
                return true
            }
            menu = m.items[i].submenu
        }
        return false
    }

    /// La opción de la barra de menús que responde a ⌘ y esa tecla (con su menú puesto al día).
    private func itemConTecla(_ tecla: String, en menu: NSMenu?) -> NSMenuItem? {
        guard let menu else { return nil }
        abrirMenu(menu)
        defer { cerrarMenu(menu) }
        for i in menu.items {
            if i.keyEquivalent == tecla && i.keyEquivalentModifierMask == .command { return i }
            if let s = itemConTecla(tecla, en: i.submenu) { return s }
        }
        return nil
    }

    /// Cierra el aviso como lo haría una persona, con «Vale» en su `NSAlert`. Quitarlo por código (`m.aviso = nil`) con la hoja abierta
    /// hace que SwiftUI cierre la hoja dentro del maquetado, y la animación de cierre vuelve a entrar en su ciclo de
    /// actualización: la app se cayó así dos veces en ~15 pasadas (18-dic, EXC_BAD_ACCESS bajo
    /// `AppKitDialogBridge.updateExistingAlert` → `NSSheetMoveHelper closeSheet`).
    func botonVale() -> NSButton? {
        guard let h = ventanaApp?.attachedSheet else { return nil }
        let botones: [NSButton] = controlesDe(h).compactMap { $0 as? NSButton }
        return botones.first { $0.title == "Vale" }
    }

    func cerrarAviso(_ m: Modelo) async {
        guard let texto = m.aviso else { return }
        _ = await esperar(tope: 3) { self.botonVale() != nil }
        guard let b = botonVale() else {
            exige(false, "el aviso «\(texto)» no salió en una hoja con «Vale»")
            m.aviso = nil
            return
        }
        b.performClick(nil)
        exige(await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && m.aviso == nil } != nil, "«Vale» no cerró el aviso «\(texto)»")
    }

    /// ⌘A como la pulsa una persona: la tecla pasa por la barra de menús («Seleccionar todo» de Edición) y su acción baja por la
    /// cadena de respondedores de la ventana con el foco. Devuelve si algún menú la atendió.
    private func teclaCmdA(en ventana: NSWindow?) -> Bool {
        guard let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0,
                                       windowNumber: ventana?.windowNumber ?? 0, context: nil, characters: "a",
                                       charactersIgnoringModifiers: "a", isARepeat: false, keyCode: 0) else { return false }
        return NSApp.mainMenu?.performKeyEquivalent(with: e) ?? false
    }

    /// Lo que hay en un menú de la barra, para que un fallo diga qué encontró: título, si está activo y su submenú.
    private func describirMenu(_ titulo: String) -> String {
        guard let m = NSApp.mainMenu?.items.first(where: { $0.title == titulo })?.submenu else {
            return "sin menú «\(titulo)» (hay: \(NSApp.mainMenu?.items.map(\.title) ?? []))"
        }
        abrirMenu(m)
        defer { cerrarMenu(m) }
        return m.items.map { i in
            let sub = i.submenu.map { s in abrirMenu(s); defer { cerrarMenu(s) }; return " [" + s.items.map { "\($0.title)\($0.isEnabled ? "" : " (inactivo)")" }.joined(separator: ", ") + "]" } ?? ""
            return "\(i.title)\(i.isEnabled ? "" : " (inactivo)")\(sub)"
        }.joined(separator: " | ")
    }

    /// Los títulos del submenú de la barra de menús en esa ruta, con su marca (`✓` delante si está activado), en orden.
    func titulosEnMenus(_ ruta: [String]) -> [String] {
        var menu = NSApp.mainMenu, abiertos: [NSMenu] = []
        defer { abiertos.reversed().forEach(cerrarMenu) }
        for titulo in ruta {
            guard let m = menu, let i = m.items.first(where: { $0.title == titulo }), let s = i.submenu else { return [] }
            abrirMenu(s)
            abiertos.append(s)
            menu = s
        }
        return menu?.items.map { ($0.state == .on ? "✓" : "") + $0.title } ?? []
    }

    /// Si la opción de la barra de menús existe y está activa (sin ejecutarla).
    func activaEnMenus(_ ruta: [String]) -> Bool? {
        var menu = NSApp.mainMenu, abiertos: [NSMenu] = []
        defer { abiertos.reversed().forEach(cerrarMenu) }
        for (k, titulo) in ruta.enumerated() {
            guard let m = menu else { return nil }
            if k > 0 { abrirMenu(m); abiertos.append(m) }
            guard let i = m.items.firstIndex(where: { $0.title == titulo }) else { return nil }
            if k == ruta.count - 1 { return m.items[i].isEnabled }
            menu = m.items[i].submenu
        }
        return nil
    }

    /// Pulsa el botón de AppKit con ese título en la ventana; si no lo hay (SwiftUI no siempre usa `NSButton`), hace lo
    /// mismo por el modelo y lo devuelve (`false`) para que el paso lo diga.
    func pulsar(_ titulo: String, en w: NSWindow?, si no: () -> Void) -> Bool {
        if let b = controlesDe(w).compactMap({ $0 as? NSButton }).first(where: { $0.title == titulo }) {
            b.performClick(nil)
            return true
        }
        no()
        return false
    }

    /// `ventana`: otra ventana que la de la app (la del escáner, B2); sin ella, la de la app o su hoja.
    func capturar(_ nombre: String, ventana otra: NSWindow? = nil) async {
        try? await Task.sleep(for: .milliseconds(400))  // que SwiftUI y el visor pinten
        // Una captura con el visor delante enseña la foto: una corrida entera pasó en verde con ella reducida a un punto (22-dic).
        if otra == nil, let d = dibujoAhora() {
            exige(d.dibujado >= 0.5 * min(Double(d.nativo), d.lienzo),
                  "captura \(nombre): la foto se ve a \(Int(d.dibujado)) px (mide \(d.nativo) y el visor \(Int(d.lienzo)))")
        }
        // Con una hoja abierta, la hoja: es otra ventana y no sale en la de la app. Su fondo es un material translúcido que la
        // captura deja transparente (85 % de los píxeles, medido), y el texto claro del modo oscuro no se vería: se aplana
        // sobre el fondo de ventana de su apariencia (resuelto a CGColor dentro de ella: fuera, sale el de la clara). Lo
        // mismo con la ventana: Studio no pinta fondo propio, y salía blanco con su texto claro encima (visto el 18-dic).
        let w = otra ?? ventanaApp
        let hoja = w?.attachedSheet
        guard let v = (hoja ?? w)?.contentView,
              let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { exige(false, "captura \(nombre)"); return }
        v.cacheDisplay(in: v.bounds, to: rep)
        var salida = rep
        if let ventana = hoja ?? w, let img = rep.cgImage,
           let ctx = CGContext(data: nil, width: img.width, height: img.height, bitsPerComponent: 8, bytesPerRow: 0,
                               space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
            var fondo = CGColor(gray: 0.15, alpha: 1)
            ventana.effectiveAppearance.performAsCurrentDrawingAppearance { fondo = NSColor.windowBackgroundColor.cgColor }
            ctx.setFillColor(fondo)
            ctx.fill(CGRect(x: 0, y: 0, width: img.width, height: img.height))
            ctx.draw(img, in: CGRect(x: 0, y: 0, width: img.width, height: img.height))
            if let plano = ctx.makeImage() { salida = NSBitmapImageRep(cgImage: plano) }
        }
        try? salida.representation(using: .png, properties: [:])?.write(to: dir.appendingPathComponent("\(nombre).png"))
    }

    /// Mide el hilo principal mientras el motor trabaja: el mayor hueco entre latidos de 5 ms (§36.20).
    final class Latido: @unchecked Sendable {
        var maximo = 0.0
        private var ultimo = Date()
        private var timer: Timer?
        @MainActor func empezar() {
            ultimo = Date()
            timer = Timer.scheduledTimer(withTimeInterval: 0.005, repeats: true) { [weak self] _ in
                guard let self else { return }
                let ahora = Date()
                self.maximo = max(self.maximo, ahora.timeIntervalSince(self.ultimo))
                self.ultimo = ahora
            }
        }
        @MainActor func parar() { timer?.invalidate() }
    }

    func ejecutar(_ m: Modelo) async {
        Guion.traza("guion: empieza")
        _ = await esperar(tope: 10) { self.ventanaApp != nil }
        if let w = ventanaApp {
            // Siempre del mismo tamaño, y sin guardarlo en las preferencias de la app de verdad (25-dic: un ensayo cortado la dejó maximizada).
            w.setFrameAutosaveName("guion")
            if let p = w.screen?.visibleFrame { w.setFrame(NSRect(x: p.minX, y: p.minY, width: min(1186, p.width), height: p.height), display: true) }
        }
        SinMirar.poner()
        // El guion se declara trabajo de usuario mientras corre (I13.6, T036): con la pantalla bloqueada o la ventana tapada y
        // nadie usándola, macOS frena la app (App Nap), y lo que mide A8 deja de ser lo que ve quien arrastra un deslizador,
        // que tiene la ventana delante. Medido el 20-dic, cuatro corridas alternas con la pantalla bloqueada: con la
        // declaración, el testigo 16,4 → 15,6 y 16,0 → 16,1 ms; sin ella, 16,9 → 74,9 y 16,9 → 83,4, frenada desde el
        // deslizador 88–93 y el hilo principal parado 550–665 ms. CEDAR_GUION_SIN_ACTIVIDAD=1 la quita, para repetirlo.
        let actividad = ProcessInfo.processInfo.environment["CEDAR_GUION_SIN_ACTIVIDAD"] == "1"
            ? nil : ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .latencyCritical], reason: "guion de CedarLabs")
        defer { if let actividad { ProcessInfo.processInfo.endActivity(actividad) } }
        modelo = m
        let t0 = Date()
        defer { terminar(t0) }
        // T043: si algo tapa la ventana, el informe dice cuándo y qué. No es un fallo por sí solo.
        let vigia = VigiaVentana()
        vigia.empieza()
        defer {
            vigia.acaba()
            if !vigia.tapadas.isEmpty { paso("ventana_tapada_t043", ["veces": vigia.tapadas.count, "encima": vigia.tapadas]) }
            if !vigia.detras.isEmpty {
                paso("sin_primer_plano_t106", ["veces": vigia.detras.count, "delante": vigia.detras])
                // Con otro programa delante no se da nada por ensayado, ni bien ni mal: hay que repetirlo.
                if !fallos.isEmpty { fallos.insert("el ensayo no vale: \(vigia.detras.count) veces sin la app delante (\(vigia.detras[0])); repetirlo", at: 0) }
            }
        }
        exige(!ficheros.isEmpty, "el guion no recibió ficheros (--lista)")
        try? await Task.sleep(for: .milliseconds(600))
        _ = await esperar(tope: 2) { NSApp.isActive }
        vigia.miraElPrincipio()
        // T033 y T036: sin el estado de ventanas de macOS, que dejaba la app sin ventana y paraba un arrastre cada 20 s.
        exige(!UserDefaults.standard.bool(forKey: "ApplePersistence") && UserDefaults.standard.object(forKey: "ApplePersistence") != nil,
              "macOS vuelve a guardar el estado de las ventanas (ApplePersistence: \(UserDefaults.standard.object(forKey: "ApplePersistence") ?? "sin poner"))")
        if ProcessInfo.processInfo.environment["CEDAR_GUION_SOLO"] == "readme" { return await capturasReadme(m) }
        await capturar("01_inicio_vacio")
        await muestrasT055(m)

        await m.importar(ficheros)
        exige(m.fotos.count == ficheros.count, "importadas \(m.fotos.count) de \(ficheros.count)")
        guard let p3 = m.fotos.first(where: { $0.nombre == "p3_16.tif" }), let jpg = m.fotos.first(where: { $0.nombre == "srgb_q90.jpg" }),
              let neg = m.fotos.first(where: { $0.nombre == "negativo_bn_16.tif" })
        else { exige(false, "faltan p3_16.tif, srgb_q90.jpg o negativo_bn_16.tif en la lista"); return }
        // Las dos fotos digitales, como las dejó 0.1: con un documento de esquema 1 (C5). La del negativo, sin documento.
        let lib = try? BibliotecaMotor(ruta: biblioteca)
        for f in [p3, jpg] {
            do { try lib?.guardar(DocumentoEdicion.neutro, foto: f.id) } catch { exige(false, "sembrar 0.1 en \(f.nombre): \(error)") }
        }
        // Escrito por fuera del modelo: sus miniaturas, como al abrir esta biblioteca (E6 las compara con lo guardado).
        m.rehacerMiniaturas([p3.id, jpg.id])
        await m.seleccionar(p3.id)
        let carga = await esperar { m.editada != nil && m.histograma != nil }
        exige(carga != nil, "la primera imagen no llegó")
        exige(m.edicion != nil, "la foto de 0.1 no se abrió con su documento de 0.1")
        let info = m.info!
        await miniaturasAlDia("abrir", m)
        paso("abrir", ["fichero": p3.nombre, "ancho": info.width, "alto": info.height, "bits": info.bits,
                       "segundos_hasta_ver": carga ?? -1, "color": info.color_source])
        await capturar("02_darkroom_abierta")
        await ajusteSinTamano()
        // Para depurar una sección sin el guion entero (T020, A8), o varias seguidas separadas por comas (lo que falla sólo
        // detrás de otra): verificar_app.sh no lo pone, y el informe queda incompleto.
        if let solas = ProcessInfo.processInfo.environment["CEDAR_GUION_SOLO"] {
            let habia = Set(m.fotos.map(\.id))
            for solo in solas.split(separator: ",") {
            switch solo {
            case "t020":
                if let g = grande { await m.importar([g]) }
                await cambioDeFotoT020(m, p3: p3, neg: neg)
            case "a8": await fluidezA8(m)
            case "t037":
                await fluidezA8(m)
                await fluidezConLoteT037(m)
            case "b1": await negativoColorB1(m, neg: neg)
            case "t041": await portanegativosT041(m)
            case "t024":
                await colaDeAvisosT024(m)
                await avisoSobreAvisoT024(m, p3: p3, jpg: jpg)
            case "b4":
                await fluidezA8(m)
                celdasSiguenAlDocumento(m, "tras A8")
                await deslizadoresB4(m)
            case "b2": await escaneoB2(m)
            case "t055": await muestraIgualT055(m)
            case "motas": await retocarDT085(m)
            case "tecnico": await tecnicoDT086(m)
            case "mascaras":
                await mascarasT069(m, digital: p3)
                await manosT069(m, digital: p3)
                await asasDeMascaraT069(m, digital: p3)
                await pincelT069(m, digital: p3)
                await rangosT069(m, digital: p3)
            case "asas_mascara":
                if m.revelado == nil { m.pasarARevelado02() }
                _ = await esperar(tope: 5) { m.revelado != nil }
                await finDeEvento("a 0.2")
                await asasDeMascaraT069(m, digital: p3)
            case "rangos": await rangosT069(m, digital: p3)
            case "mascaras_a8":
                await fluidezManosT069(m)
                await fluidezPincelT069(m)
                await fluidezRangosT069(m)
            case "camara": await camaraT059(m)
            case "t018": await verticalT018(m)
            case "recorte":
                if m.revelado == nil { m.pasarARevelado02() }
                _ = await esperar(tope: 5) { m.revelado != nil }
                await finDeEvento("a 0.2")
                await herramientaRecorte(m, p3)
                await geometriaG4(m, p3)
            case "guiada":
                if m.revelado == nil { m.pasarARevelado02() }
                _ = await esperar(tope: 5) { m.revelado != nil }
                await finDeEvento("a 0.2")
                await lineasT034(m, p3)
            case "asas":
                if m.revelado == nil { m.pasarARevelado02() }
                _ = await esperar(tope: 5) { m.revelado != nil }
                await finDeEvento("a 0.2")
                await ajusteSinTamano()
                await asasConTecladoT030(m, p3)
            case "carretes":
                for f in [jpg, p3, neg] {
                    await m.seleccionar(f.id)
                    _ = await esperar(tope: 5) { m.seleccion == f.id && m.editada != nil }
                    if m.revelado == nil { m.pasarARevelado02() }
                    _ = await esperar(tope: 5) { m.revelado != nil }
                    await finDeEvento("a 0.2")
                }
                if case let .proceso2(r) = m.documento, let bn = try? r.conMaterial("negative_bw") {
                    m.confirmar(.proceso2(bn), desde: m.documento, nombre: "Material")
                    await finDeEvento("material")
                }
                await seccionE4(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
                await seccionE5(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
            case "x7": await seccionX7(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
            case "a02":
                for (f, v) in [(jpg, 0.1), (neg, 0.2), (p3, 0.5)] {
                    await m.seleccionar(f.id)
                    _ = await esperar(tope: 5) { m.seleccion == f.id && m.editada != nil }
                    if m.revelado == nil { m.pasarARevelado02() }
                    _ = await esperar(tope: 5) { m.revelado != nil }
                    await finDeEvento("a 0.2")
                    // Cada una con lo suyo guardado, como llegan en el guion entero.
                    if case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", v) {
                        m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                        await finDeEvento("exposición")
                    }
                }
                m.espacio = .studio
                try? await Task.sleep(for: .milliseconds(500))
                m.espacio = .darkroom
            case "contactos": await conCopias(m, []) { _ in await hojaDeContactosT077(m) }
            case "elegir": await conCopias(m, []) { _ in await elegirT078(m) }
            case "quitar": await conCopias(m, []) { _ in await quitarT082(m) }
            case "abriendo": await abriendoConCopias(m)
            case "auto": await conCopias(m, []) { _ in await automaticoT079(m) }
            case "guia": await conCopias(m, [("guia.jpg", "srgb_q90.jpg")]) { await guiaSobreLaFotoT095(m, $0) }
            case "recetas": await conCopias(m, [("recetas1.jpg", "srgb_q90.jpg"), ("recetas2.tif", "p3_16.tif")]) { await recetasT026(m, $0) }
            case "ajustes": await conCopias(m, [("ajustes1.jpg", "srgb_q90.jpg"), ("ajustes2.tif", "p3_16.tif")]) { await ajustesMascaraT071(m, $0) }
            case "cuentagotas": await conCopias(m, []) { _ in await cuentagotasT095(m) }
            case "curva": await conCopias(m, []) { _ in await curvaT080(m) }
            case "color": await conCopias(m, []) { _ in await colorT081(m) }
            case "secciones": await conCopias(m, []) { _ in await seccionesT083(m, p3) }
            case "varias": await conCopias(m, []) { _ in await variasT085(m) }
            case "leer": await conCopias(m, []) { _ in await leerT086(m) }
            case "vistas": await vistasT088(m)
            case "proceso": await procesoT094(m)
            case "fotograma": await fotogramaT097(m)
            case "discos": await discosT101(m)
            case "conversion": await conversionT095(m)
            case "copiar": await copiarFotoT095(m)
            case "receta": await recetaDeLaFotoT098(m)
            case "proporcion": await proporcionPropiaT099(m)
            case "datos": await datosFotoT018(m)
            case "ver": await verT088(m)
            case "clic": await clicZoomT092(m)
            case "comparar": await conCopias(m, []) { _ in await compararT087(m) }
            case "historial": await conCopias(m, []) { _ in await historialT084(m) }
            case "biblioteca": await bibliotecaSuelta(m)
            case "azar": await azarT090(m)
            case "t046":
                await flechasT046(m, digital: p3)
                await proporcionesT049(m)
            default: exige(false, "CEDAR_GUION_SOLO=\(solo): no es t020, a8, t037, b1, t041, t024, b4, b2, t046, t055, motas, tecnico, mascaras, camara, recorte, carretes, contactos, elegir, quitar, auto, curva, color, secciones, varias, leer, vistas, ver, comparar, historial, biblioteca ni t018")
            }
            if solas.contains(",") { await comoEstaba(String(solo), m, habia: habia) }
            }
            return
        }

        // Exposición y contraste de 0.1, como los haría un deslizador: previsualizar varios valores y confirmar uno.
        let latido = Latido()
        latido.empezar()
        var lat: [Double] = []
        let base = m.documento
        for i in 1...20 {
            guard var d = m.edicion else { break }
            d.exposicion = Double(i) * 0.05
            let antes = m.editada
            m.previsualizar(d)
            if let s = await esperar({ m.editada !== antes && m.edicion?.exposicion == d.exposicion }) { lat.append(s) }
        }
        m.confirmar(m.documento, desde: base, nombre: "Exposición")
        await finDeEvento("exposición")
        if var d2 = m.edicion {
            d2.contraste = 40
            let antesC = m.documento
            m.previsualizar(d2)
            _ = await esperar { m.editada != nil }
            m.confirmar(.proceso1(d2), desde: antesC, nombre: "Contraste")
            await finDeEvento("contraste")
        }
        _ = await esperar { m.histograma != nil }
        latido.parar()
        lat.sort()
        let p50 = lat.isEmpty ? -1 : lat[lat.count / 2], p95 = lat.isEmpty ? -1 : lat[min(lat.count - 1, lat.count * 95 / 100)]
        await miniaturasAlDia("deslizar_exposicion", m)
        paso("deslizar_exposicion", ["muestras": lat.count, "p50_ms": p50 * 1000, "p95_ms": p95 * 1000,
                                     "hueco_max_hilo_principal_ms": latido.maximo * 1000, "lado_vista": max(m.editada?.width ?? 0, m.editada?.height ?? 0)])
        exige(lat.count >= 15, "sólo \(lat.count) de 20 revelados llegaron")
        exige(latido.maximo < 0.1, "el hilo principal se paró \(Int(latido.maximo * 1000)) ms")
        exige(m.edicion?.exposicion == 1 && m.edicion?.contraste == 40, "documento \(m.documento)")
        await capturar("03_exposicion_contraste")

        m.comparar = true
        m.division = 0.5
        _ = await esperar { m.original != nil }
        exige(m.original != nil, "el original para comparar no llegó")
        // En 0.1, el «antes» es el original tal cual (el revelado neutro de 0.1), y se llama «Original».
        let neutro01 = await m.revelarAparte(.proceso1(.neutro))
        exige(neutro01 != nil && bytes(m.original) == bytes(neutro01) && m.nombreAntes == "Original",
              "en 0.1, el «antes» no es el original tal cual (\(m.nombreAntes))")
        await capturar("04_comparar")
        m.comparar = false

        let sinMarca = m.editada
        m.marcaRecorte = true
        exige(await esperar { m.editada !== sinMarca } != nil, "el revelado con la marca de recorte no llegó")
        await capturar("05_marca_recorte")
        m.marcaRecorte = false

        // Deshacer y rehacer.
        m.undoManager?.undo()
        exige(m.edicion?.contraste == 0 && m.edicion?.exposicion == 1, "deshacer 1: \(m.documento)")
        m.undoManager?.undo()
        exige(m.edicion?.esNeutro == true, "deshacer 2: \(m.documento)")
        m.undoManager?.redo()
        m.undoManager?.redo()
        exige(m.edicion?.exposicion == 1 && m.edicion?.contraste == 40, "rehacer: \(m.documento)")
        await miniaturasAlDia("deshacer_rehacer", m)
        paso("deshacer_rehacer", ["ok": m.edicion?.exposicion == 1 && m.edicion?.contraste == 40])

        // 100 % pide la resolución completa.
        m.zoom(.cien)
        let completa = await esperar(tope: 20) { (m.editada?.width ?? 0) == info.width || (m.editada?.height ?? 0) == info.height }
        exige(completa != nil, "al 100 % no llegó la resolución completa")
        await miniaturasAlDia("cien_por_cien", m)
        paso("cien_por_cien", ["segundos": completa ?? -1, "aumento": m.aumento])
        await capturar("06_cien_por_cien")
        m.zoom(.ajustar)

        // Exportar y comprobar el original.
        let origen = URL(fileURLWithPath: p3.path)
        let huella = try? Data(contentsOf: origen)
        let destino = dir.appendingPathComponent("exportada.tif")
        let te = Date()
        await m.exportar(formato: .tiff16, a: destino)
        let r = m.ultimaExportacion
        exige(r?.source_unchanged == true && r?.bits == 16, "exportación \(String(describing: r))")
        exige((try? Data(contentsOf: origen)) == huella, "el original cambió")
        await miniaturasAlDia("exportar", m)
        paso("exportar", ["segundos": Date().timeIntervalSince(te), "bytes": r?.bytes ?? 0, "original_intacto": r?.source_unchanged ?? false])
        await capturar("07_exportada")

        // La edición quedó en la biblioteca.
        let v01 = m.edicion
        exige(v01 != nil && (try? lib?.edicion(foto: p3.id)) ?? nil == v01, "la biblioteca no guardó la edición")

        // Copiar y pegar ajustes a otra foto, restablecer y deshacer el restablecimiento (los menús de la app).
        let editado = m.documento
        m.copiarAjustes()
        await m.seleccionar(jpg.id)
        exige(m.edicion?.esNeutro == true, "la otra foto no empieza neutra: \(m.documento)")
        m.pegarAjustes()
        await finDeEvento("pegar")
        exige(m.documento == editado, "pegar ajustes no dejó los copiados")
        exige(.proceso1((try? lib?.edicion(foto: jpg.id) ?? nil) ?? .neutro) == editado, "lo pegado no quedó en la biblioteca")
        m.restablecer()
        await finDeEvento("restablecer")
        exige(m.edicion?.esNeutro == true, "restablecer no dejó la foto neutra")
        m.undoManager?.undo()
        exige(m.documento == editado, "deshacer el restablecimiento no devolvió lo pegado")
        await miniaturasAlDia("copiar_pegar_restablecer", m)
        paso("copiar_pegar_restablecer", ["ok": m.documento == editado])

        await seccionC5(m, p3: p3, jpg: jpg, neg: neg, lib: lib, v01: v01)
        await seccionC4C6(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionD5D6(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionNegativo(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionD7(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionD1(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionD3(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionD4(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE1(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE2(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE3(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE4(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE5(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE7(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionE6(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionX6(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        await seccionX8(m, p3: p3, jpg: jpg, neg: neg, lib: lib)
        // Cada una deja la biblioteca como estaba: las de después cuentan con las tres fotos y con sus revelados.
        for seccion: () async -> Void in [
            { await self.hojaDeContactosT077(m) }, { await self.elegirT078(m) }, { await self.datosFotoT018(m) }, { await self.quitarT082(m) }, { await self.discosT101(m) }, { await self.copiarFotoT095(m) }, { await self.conversionT095(m) }, { await self.automaticoT079(m) }, { await self.cuentagotasT095(m) }, { await self.conCopias(m, [("guia.jpg", "srgb_q90.jpg")]) { await self.guiaSobreLaFotoT095(m, $0) } },
            { await self.conCopias(m, [("ajustes1.jpg", "srgb_q90.jpg"), ("ajustes2.tif", "p3_16.tif")]) { await self.ajustesMascaraT071(m, $0) } },
            { await self.conCopias(m, [("recetas1.jpg", "srgb_q90.jpg"), ("recetas2.tif", "p3_16.tif")]) { await self.recetasT026(m, $0) } },
            { await self.curvaT080(m) }, { await self.colorT081(m) }, { await self.seccionesT083(m, p3) }, { await self.variasT085(m) },
            { await self.leerT086(m) }, { await self.vistasT088(m) }, { await self.procesoT094(m) }, { await self.fotogramaT097(m) }, { await self.recetaDeLaFotoT098(m) }, { await self.proporcionPropiaT099(m) }, { await self.verT088(m) }, { await self.compararT087(m) },
            { await self.historialT084(m) }, { await self.bibliotecaT090(m) }, { await self.clicZoomT092(m) }, { await self.abriendoConCopias(m) },
        ] { await conCopias(m, []) { _ in await seccion() } }
        await seccionX7(m, p3: p3, jpg: jpg, neg: neg, lib: lib)

        await herramientaRecorte(m, p3)
        await geometriaG4(m, p3)
        await lineasT034(m, p3)
        await fluidezA8(m)
        celdasSiguenAlDocumento(m, "tras A8")
        await fluidezManosT069(m)
        await fluidezPincelT069(m)
        await fluidezRangosT069(m)
        await deslizadoresB4(m)
        await fluidezConLoteT037(m)
        await flechasT046(m, digital: p3)
        await mascarasT069(m, digital: p3)
        await manosT069(m, digital: p3)
        await asasDeMascaraT069(m, digital: p3)
        await pincelT069(m, digital: p3)
        await rangosT069(m, digital: p3)
        await proporcionesT049(m)
        await cambioDeFotoT020(m, p3: p3, neg: neg)
        await colaDeAvisosT024(m)
        // Al final: importa una cuarta foto, y lo de antes cuenta con tres.
        await negativoColorB1(m, neg: neg)
        await portanegativosT041(m)
        await retocarDT085(m)
        await tecnicoDT086(m)
        await camaraT059(m)
        await muestraIgualT055(m)
        await verticalT018(m)

        m.espacio = .studio
        try? await Task.sleep(for: .milliseconds(800))
        await capturar("08_studio")
        m.espacio = .darkroom
    }

    // C5: pasar al revelado de 0.2 crea una versión; la de 0.1 no cambia y se puede volver a ella.
    private func seccionC5(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?, v01: DocumentoEdicion?) async {
        await m.seleccionar(p3.id)
        let antesVersiones = (try? lib?.versiones(foto: p3.id)) ?? []
        m.pasarARevelado02()
        let versiones = (try? lib?.versiones(foto: p3.id)) ?? []
        exige(versiones.count == antesVersiones.count + 1, "versiones \(antesVersiones.count) → \(versiones.count)")
        exige(m.revelado != nil && !m.secciones.isEmpty, "tras pasar a 0.2 no hay revelado de 0.2 o el inspector está vacío")
        if let vieja = versiones.first(where: { $0.id == antesVersiones.first { $0.current }?.id }),
           let nueva = versiones.first(where: { $0.current }) {
            m.elegirVersion(vieja)
            exige(m.edicion == v01, "la versión de 0.1 cambió al pasar a 0.2: \(m.documento)")
            m.elegirVersion(nueva)
            exige(m.revelado != nil, "volver a la versión de 0.2")
        } else { exige(false, "no se encuentran la versión de 0.1 y la nueva") }
        await miniaturasAlDia("pasar_a_02", m)
        paso("pasar_a_02", ["versiones": versiones.map(\.name), "secciones": m.secciones.map(\.id)])
    }

    // C4 y C6: un control de 0.2 cambia la imagen; arrastrar no deja deshacer ni guarda; soltar, sí; reabrir enseña lo
    // mismo; el valor por defecto vuelve en un paso de deshacer.
    private func seccionC4C6(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        _ = await esperar { m.editada != nil }
        let controles = m.secciones.flatMap(\.controles)
        if let exp = controles.first(where: { $0.id == "light.exposure" }), let temp = controles.first(where: { $0.id == "wb.temp" }) {
            let anterior = m.documento, antesImg = m.editada, bytesAntes = bytes(m.editada)
            m.previsualizar(exp, enseñado: 1.0)
            // Se espera a que cambien los píxeles, no a que llegue otra imagen: la que llega puede ser el revelado que pidió
            // el paso anterior al soltar, del mismo documento (dos falsos «no cambió» el 17-dic).
            exige(await esperar { m.editada !== antesImg && bytes(m.editada) != bytesAntes } != nil, "la exposición de 0.2 no cambió la imagen")
            exige(m.undoManager?.canUndo == false, "arrastrar dejó un paso de deshacer")
            exige(valorEnBiblioteca(lib, p3.id, "light.exposure") == 0, "arrastrar guardó")
            m.confirmar(exp, desde: anterior)
            await finDeEvento("exposición 0.2")
            exige(m.undoManager?.undoActionName == exp.nombre, "soltar no dejó «\(exp.nombre)» para deshacer: \(m.undoManager?.undoActionName ?? "-")")
            exige(valorEnBiblioteca(lib, p3.id, "light.exposure") == 1, "soltar no guardó")
            // La temperatura, en su escala relativa: +30 es más cálida que el tal cual.
            let antesT = m.documento, imgT = m.editada, bytesT = bytes(m.editada)
            m.previsualizar(temp, enseñado: 30)
            exige(await esperar { m.editada !== imgT && bytes(m.editada) != bytesT } != nil, "la temperatura de 0.2 no cambió la imagen")
            m.confirmar(temp, desde: antesT)
            await finDeEvento("temperatura")
            exige(abs(m.enseñado(temp) - 30) < 1e-6 && (valorEnBiblioteca(lib, p3.id, "wb.temp") ?? 0) > 6500,
                  "la temperatura +30: \(m.enseñado(temp)), en el documento \(valorEnBiblioteca(lib, p3.id, "wb.temp") ?? -1)")
            await capturar("08_revelado_02")
            await m.seleccionar(jpg.id)
            await m.seleccionar(p3.id)
            exige(m.valorDocumento("light.exposure") == 1 && abs(m.enseñado(temp) - 30) < 1e-6, "al reabrir no están los mismos valores")
            m.restablecer(exp)
            await finDeEvento("valor por defecto")
            exige(m.valorDocumento("light.exposure") == 0 && valorEnBiblioteca(lib, p3.id, "light.exposure") == 0,
                  "el valor por defecto no volvió o no se guardó")
            m.undoManager?.undo()
            exige(m.valorDocumento("light.exposure") == 1, "deshacer el valor por defecto")
            await miniaturasAlDia("control_02", m)
            paso("control_02", ["ok": m.valorDocumento("light.exposure") == 1, "temperatura_k": valorEnBiblioteca(lib, p3.id, "wb.temp") ?? -1])
        } else { exige(false, "el inspector de un digital sin exposición o sin temperatura") }
    }

    // I13.2, D5 y D6: el perfil cambia la imagen, deja un paso de deshacer y se guarda; su intensidad sólo actúa con uno
    // elegido. El blanco y negro apaga lo que sólo mueve el color y enciende la mezcla B/N, que mueve la imagen; con un
    // perfil B/N, el interruptor no lo quita.
    private func seccionD5D6(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        let todos = m.secciones.flatMap(\.controles)
        if m.secciones.first?.id == "perfil", let intensidad = todos.first(where: { $0.id == "profile.amount" }),
           let sat = todos.first(where: { $0.id == "color.saturation" }), let rojos = todos.first(where: { $0.id == "bw.red" }) {
            exige(m.aspecto?.perfil == "lc.color" && !m.activo(intensidad), "con el perfil por defecto, la intensidad se ve activa")
            _ = await esperar { m.editada != nil }
            var img = m.editada, b0 = bytes(m.editada)
            m.cambiarPerfil("lc.vivid")
            await finDeEvento("perfil")
            exige(await esperar { m.editada !== img && bytes(m.editada) != b0 } != nil, "el perfil no cambió la imagen")
            exige(m.undoManager?.undoActionName == "Perfil", "elegir perfil no dejó «Perfil» para deshacer")
            exige(aspectoEnBiblioteca(lib, p3.id)?.perfil == "lc.vivid", "el perfil no se guardó")
            exige(m.activo(intensidad), "con un perfil elegido, la intensidad sigue apagada")
            img = m.editada; b0 = bytes(m.editada)
            m.cambiarBlancoYNegro(true)
            await finDeEvento("blanco y negro")
            exige(await esperar { m.editada !== img && bytes(m.editada) != b0 } != nil, "el blanco y negro no cambió la imagen")
            exige(m.aspecto?.bn == true && !m.activo(sat) && m.motivo(sat) == sat.soloColor && m.activo(rojos),
                  "en blanco y negro: la saturación \(m.activo(sat)), la mezcla B/N \(m.activo(rojos))")
            let antes = m.documento
            img = m.editada; b0 = bytes(m.editada)
            m.previsualizar(rojos, enseñado: rojos.max)
            exige(await esperar { m.editada !== img && bytes(m.editada) != b0 } != nil, "la mezcla B/N no cambió la imagen")
            m.confirmar(rojos, desde: antes)
            await finDeEvento("mezcla B/N")
            exige(m.activo(sat), "con la mezcla B/N, la saturación sigue apagada (ya actúa a través de ella)")
            await capturar("10_perfil_bn")
            m.cambiarBlancoYNegro(false)
            m.cambiarPerfil("lc.mono")
            await finDeEvento("perfil monocromo")
            exige(m.aspecto?.bn == true && m.aspecto?.bnPorPerfil == true, "el perfil monocromo no revela en blanco y negro")
            m.cambiarPerfil("lc.color")
            await finDeEvento("perfil por defecto")
            exige(m.aspecto?.bn == false && m.activo(sat) && !m.activo(rojos), "de vuelta al color, la mezcla B/N sigue encendida")
            await miniaturasAlDia("perfil_bn_02", m)
            paso("perfil_bn_02", ["perfil": aspectoEnBiblioteca(lib, p3.id)?.perfil ?? "-",
                                  "bw_rojos": valorEnBiblioteca(lib, p3.id, "bw.red") ?? -1])
        } else { exige(false, "el inspector de un digital sin «Perfil y tratamiento» primero, o sin sus controles") }
    }

    // El negativo: material, medida, la conversión avanzada y su rango, que mueve la imagen.
    private func seccionNegativo(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        await m.seleccionar(neg.id)
        _ = await esperar { m.editada != nil }
        exige(m.revelado?.material == "digital", "la foto nueva no empieza como digital de 0.2")
        m.cambiarMaterial("negative_bw")
        exige(await esperar { m.revelado?.material == "negative_bw" && !m.midiendo } != nil, "el negativo no se midió")
        exige(m.secciones.first?.id == "negativo", "con un negativo, la primera sección no es la conversión")
        m.cambiarAvanzado(true)
        await finDeEvento("avanzada")
        if let rango = m.secciones.flatMap(\.controles).first(where: { $0.id == "negative.range" }) {
            exige(m.activo(rango), "el rango no se activa con la conversión avanzada")
            _ = await esperar { m.editada != nil }
            let anterior = m.documento, img = m.editada, b0 = bytes(m.editada)
            m.previsualizar(rango, enseñado: rango.max)
            exige(await esperar { m.editada !== img && bytes(m.editada) != b0 } != nil, "el rango del negativo no cambió la imagen")
            m.confirmar(rango, desde: anterior)
            await finDeEvento("rango")
            await capturar("09_negativo_02")
            await miniaturasAlDia("negativo_02", m)
            paso("negativo_02", ["material": m.revelado?.material ?? "-", "avanzado": m.revelado?.avanzado ?? false,
                                 "rango": m.valorDocumento("negative.range") ?? -1])
        } else { exige(false, "el inspector del negativo sin rango") }
    }

    // I13.2, D7: el negativo avanzado (DT033). El tono, desde su menú en la ventana (el desplegable de SwiftUI, con su
    // acción, como lo usaría la persona); y el cuentagotas de la base con un clic de verdad en el visor (eventos del ratón
    // a la ventana): el documento es el que da el motor para ese punto. Dos pasos de
    // deshacer vuelven al documento de antes, para que lo que sigue parta de lo mismo.
    // La sesión del motor, aparte, sobre el mismo fichero: la referencia de lo que el clic tiene que elegir.
    private func seccionD7(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        if m.revelado?.avanzado == true, let ses = try? SesionMotor(ruta: neg.path) {
            let tPaso = Date()
            let antes = m.documento
            m.zoom(.ajustar)
            exige(await esperar { self.menu("Lineal") } != nil, "la conversión avanzada no enseña el menú del tono en «Lineal»")
            _ = await esperar { m.editada != nil }
            let img0 = bytes(m.editada)
            // SwiftUI rellena el menú al abrirlo: sin abrir, `itemTitles` está vacío, y pedírselo a su delegado
            // (`menuNeedsUpdate`) tampoco lo llena (medido el 18-dic). Se abre de verdad y se elige con él abierto.
            if let pop = self.controles().compactMap({ $0 as? NSPopUpButton }).first(where: { $0.title == "Lineal" }) {
                let elector = ElectorMenu(pop, "Laboratorio, duro")
                exige(elector.abrirYElegir(), "abierto el menú del tono, no tenía «Laboratorio, duro»: \(elector.vistas)")
            } else { exige(false, "no hay menú del tono en «Lineal»") }
            let tono = await esperar { m.revelado?.eleccionesNegativo?.tono == "lab_hard" } != nil
            exige(tono, "elegir «Laboratorio, duro» en el menú no cambió el tono del documento")
            await finDeEvento("tono")
            exige(await esperar { m.editada != nil && bytes(m.editada) != img0 } != nil, "el tono no cambió la imagen")
            let conTono = m.revelado
            m.cuentagotasBase = true
            exige(await esperar(tope: 2) { self.lienzo()?.cuentagotas != nil } != nil, "con el cuentagotas activo, el visor no lo sabe")
            // Un punto sin simetría (ni x ni y en el centro, y la foto cambia en las dos direcciones): un eje invertido o
            // cambiado elegiría otro color. Y en el centro de un píxel del escaneo (384 × 256): en 0,25, la frontera entre dos, el
            // redondeo del clic elegía uno u otro según dónde cayera la ventana (25-dic, una corrida de cada tres).
            let (x, y) = (115.5 / 384, 64.5 / 256)
            let pulsado = clicEnVisor(x, y) { !m.cuentagotasBase }
            exige(pulsado == nil, "no se pudo pulsar en el visor: \(pulsado ?? "")")
            let elegida = await esperar { m.revelado?.eleccionesNegativo?.base != nil } != nil
            exige(elegida, "el clic del cuentagotas no eligió la base (aviso: \(m.aviso ?? "-"))")
            await finDeEvento("base")
            let delMotor = conTono.flatMap { try? ses.elegirBase($0, x: x, y: y) }
            let igual = delMotor != nil && m.revelado == delMotor
            exige(igual, "la base del clic no es la que da el motor en ese punto del visor")
            exige(!m.cuentagotasBase && self.lienzo()?.cuentagotas == nil, "el cuentagotas sigue activo tras elegir")
            exige(await esperar { self.menu("Laboratorio, duro") } != nil, "el menú del tono no enseña el tono elegido")
            // La muestra de la base y «Quitar» son de SwiftUI, no controles de AppKit: se ven en la captura.
            await capturar("16_negativo_avanzado")
            m.quitarBase()
            await finDeEvento("quitar la base")
            exige(m.revelado == conTono, "quitar la base no vuelve al documento con el tono y sin base")
            for _ in 0..<3 { m.undoManager?.undo() }
            exige(m.documento == antes, "tres deshacer no vuelven a antes del tono y la base")
            await miniaturasAlDia("negativo_avanzado_02", m)
            paso("negativo_avanzado_02", ["tono_por_el_menu": tono, "base_del_clic_igual_al_motor": igual,
                                          "segundos": Date().timeIntervalSince(tPaso)])
        } else { exige(false, "el negativo no quedó en «Avanzada» o sin sesión: el paso del negativo avanzado no se puede hacer") }
    }

    // I13.2, D1: en 0.2, el «antes» es el revelado por defecto con la misma interpretación (el negativo, convertido),
    // bit a bit; no el original tal cual.
    // `\` lo enseña a pantalla completa y `Y`, al lado; mover un control del revelado no lo cambia, y cambiar la
    // interpretación (el material) sí, al revelado por defecto de la nueva.
    private func seccionD1(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        if let defecto = try? m.revelado?.sinRevelado(), let ref = await m.revelarAparte(.proceso2(defecto)),
           let exp = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }),
           let con = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.contrast" }) {
            // Un ajuste del revelado primero: sin él, el «antes» y el revelado son la misma imagen y no se distinguen.
            let docE = m.documento
            m.previsualizar(exp, enseñado: 1.0)
            m.confirmar(exp, desde: docE)
            await finDeEvento("exposición antes del «antes»")
            let distintos = await esperar { m.editada != nil && bytes(m.editada) != bytes(ref) } != nil
            exige(distintos, "con la exposición +1, el revelado sigue igual que el «antes»: el paso no distinguiría uno del otro")
            m.verAntes = true
            let igual = await esperar { m.imagenVisor != nil && bytes(m.imagenVisor) == bytes(ref) } != nil
            exige(igual, "el visor no enseña como «antes» del negativo su revelado por defecto con la misma interpretación")
            exige(!m.divisionVisible, "a pantalla completa, el visor pinta la división")
            exige(m.nombreAntes == "Antes", "en 0.2 el «antes» se llama \(m.nombreAntes)")
            await capturar("11_antes_negativo")
            m.verAntes = false
            m.comparar = true
            m.division = 0.5
            exige(m.divisionVisible && bytes(m.imagenVisor) == bytes(m.editada), "con la división, el visor no pinta el revelado")
            let pedidos = m.pedidosAntes
            let doc0 = m.documento
            m.previsualizar(con, enseñado: 40)
            m.confirmar(con, desde: doc0)
            await finDeEvento("contraste con el antes al lado")
            exige(m.pedidosAntes == pedidos, "mover el contraste volvió a pedir el «antes» (\(m.pedidosAntes - pedidos) veces)")
            await capturar("12_antes_y_despues")
            m.cambiarMaterial("digital")
            await finDeEvento("material digital con el antes al lado")
            var refDigital: CGImage?
            if let d = try? m.revelado?.sinRevelado() { refDigital = await m.revelarAparte(.proceso2(d)) }
            let cambia = await esperar { refDigital != nil && bytes(m.original) == bytes(refDigital) && bytes(m.original) != bytes(ref) } != nil
            exige(cambia, "al cambiar la interpretación, el «antes» no pasó al revelado por defecto de la nueva")
            m.comparar = false
            exige(m.original == nil, "sin enseñar el «antes», se queda guardado (y no se comprobaría si sigue valiendo)")
            await miniaturasAlDia("antes_02", m)
            paso("antes_02", ["igual_al_revelado_por_defecto": igual, "sigue_a_la_interpretacion": cambia])

            // I13.2, D2: la marca de recorte (`J`) en 0.2 es la del motor (el mapa de lo no capturado), bit a bit, y no avisa.
            // Con los blancos arriba: desde el proceso 28 la exposición sola ya no recorta (T094).
            let sinBlancos = m.documento
            let docM = (try? m.revelado?.fijando("light.whites", 100)).flatMap { $0 }.map { Documento.proceso2($0) } ?? sinBlancos
            m.confirmar(docM, desde: sinBlancos, nombre: "guion: los blancos arriba")
            await finDeEvento("los blancos arriba, para la marca")
            let conMarca = await m.revelarAparte(docM, marcaRecorte: true), sinMarca = await m.revelarAparte(docM)
            exige(conMarca != nil && bytes(conMarca) != bytes(sinMarca), "la marca de 0.2 del motor no marca nada en el negativo")
            await cerrarAviso(m)
            m.marcaRecorte = true
            let marcada = await esperar { bytes(m.editada) == bytes(conMarca) } != nil
            exige(marcada && m.aviso == nil, "la vista con la marca de 0.2 no es la del motor (aviso: \(m.aviso ?? "-"))")
            await capturar("13_marca_02")
            m.marcaRecorte = false
            exige(await esperar { bytes(m.editada) == bytes(sinMarca) } != nil, "quitar la marca no vuelve a la vista sin ella")
            m.undoManager?.undo()
            exige(await esperar { m.documento == sinBlancos } != nil, "los blancos de la marca no se deshacen")
            await finDeEvento("los blancos, deshechos")
            await miniaturasAlDia("marca_02", m)
            paso("marca_02", ["igual_al_motor": marcada])
        } else { exige(false, "el negativo sin documento de 0.2, sin revelado de referencia o sin exposición") }
    }

    // I13.2, D3: copiar y pegar por grupos en 0.2. Del negativo (ya digital) se copia sólo «Color», con la saturación y
    // la exposición movidas (la p3 ya tiene +1: el negativo, +2): en la p3 cambia su saturación y nada más, en un paso de
    // deshacer. Y con «Conversión del negativo», de un negativo a un digital, la conversión no viaja y se dice; lo demás,
    // sí.
    private func seccionD3(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        if let sat = m.secciones.flatMap(\.controles).first(where: { $0.id == "color.saturation" }),
           let exp = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) {
            let tPegar = Date()
            for (c, v) in [(sat, 30.0), (exp, 2.0)] {
                let doc0 = m.documento
                m.previsualizar(c, enseñado: v)
                m.confirmar(c, desde: doc0)
                await finDeEvento("\(c.id) para copiar")
            }
            let expOrigen = m.valorDocumento("light.exposure")
            m.copiarAjustes()
            let hoja = { self.ventanaApp?.attachedSheet }
            let abierta = await esperar { hoja() != nil } != nil
            exige(m.eligiendoGrupos && abierta, "en 0.2, copiar no abre la hoja de grupos")
            m.gruposElegidos = ["color"]
            await capturar("14_copiar_grupos")
            m.copiarGrupos()
            exige(!m.eligiendoGrupos && m.gruposCopiados == ["color"], "lo copiado: \(m.gruposCopiados ?? [])")
            exige(await esperar { hoja() == nil } != nil, "la hoja de copiar no se cerró")
            await m.seleccionar(p3.id)
            let antes = m.documento, expAntes = m.valorDocumento("light.exposure")
            exige(m.valorDocumento("color.saturation") != 30 && expAntes != expOrigen,
                  "la p3 ya tenía la saturación o la exposición del negativo (\(expAntes ?? -1) frente a \(expOrigen ?? -1)): el paso no distinguiría nada")
            await cerrarAviso(m)
            m.pegarAjustes()
            await finDeEvento("pegar por grupos")
            let pegada = m.valorDocumento("color.saturation"), expDespues = m.valorDocumento("light.exposure")
            exige(pegada == 30 && expDespues == expAntes && m.aviso == nil,
                  "pegar «Color»: saturación \(pegada ?? -1), exposición \(expAntes ?? -1) → \(expDespues ?? -1), aviso \(m.aviso ?? "-")")
            m.undoManager?.undo()
            exige(m.documento == antes, "un deshacer no devuelve la foto a antes de pegar")
            // La conversión, de un negativo B/N a un digital: no viaja, se dice, y lo demás sí.
            await m.seleccionar(neg.id)
            m.cambiarMaterial("negative_bw")
            exige(await esperar { m.revelado?.material == "negative_bw" && !m.midiendo } != nil, "el negativo no se volvió a medir")
            let tConversion = Date()
            let materialCopiado = m.revelado?.material ?? "-"
            m.copiarAjustes()
            m.gruposElegidos = ["convertNegative", "light"]
            m.copiarGrupos()
            await m.seleccionar(p3.id)
            await cerrarAviso(m)
            m.pegarAjustes()
            await finDeEvento("pegar la conversión a un digital")
            let dicho = m.aviso?.contains("La conversión del negativo no se pegó") == true
            exige(dicho && m.revelado?.material == "digital" && m.valorDocumento("light.exposure") == expOrigen,
                  "la conversión a un digital: aviso \(m.aviso ?? "-"), copiado \(materialCopiado), material \(m.revelado?.material ?? "-")")
            m.undoManager?.undo()
            await cerrarAviso(m)
            await miniaturasAlDia("pegar_02", m)
            paso("pegar_02", ["solo_el_grupo": pegada == 30 && expDespues == expAntes, "conversion_dicha": dicho,
                              "segundos": Date().timeIntervalSince(tPegar), "segundos_conversion": Date().timeIntervalSince(tConversion)])
        } else { exige(false, "sin los controles de saturación o de exposición en 0.2") }
    }

    // I13.2, D4: un preset de fábrica en la p3 («Color vivo», Vivid Pop: el contraste a 18). Al 100 %, lo que da el
    // motor; la cantidad se compone sobre la foto de antes del preset (al 50 % y al 200 %, el preset sobre ese documento,
    // no sobre el del 100 %), cada cambio en un paso de deshacer. Deshacer quita la cantidad, como en Lightcraft, y tres
    // deshacer vuelven a antes.
    private func seccionD4(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        if let r0 = m.revelado, m.valorDocumento("light.contrast") != 18 {
            let tPreset = Date()
            let antes = m.documento
            let n0 = deslizadores
            m.aplicarPreset("lc.vivid-pop")
            await finDeEvento("aplicar un preset")
            let al100 = try? r0.conPreset("lc.vivid-pop", cantidad: 100)
            var bien = al100 != nil && m.revelado == al100 && m.presetVigente?.cantidad == 100
            exige(bien, "el preset al 100 %: contraste \(m.valorDocumento("light.contrast") ?? -1), aviso \(m.aviso ?? "-")")
            // La cantidad aparece en la ventana: un deslizador más que antes de aplicar.
            let enLaVentana = await esperar { self.menu("Aplicar un preset") && self.deslizadores == n0 + 1 } != nil
            exige(enLaVentana, "el menú de presets o la cantidad no están en la ventana (deslizadores: \(n0) → \(deslizadores))")
            bien = bien && enLaVentana
            await capturar("15_preset")
            for v in [50.0, 200.0] {
                let doc0 = m.documento
                m.previsualizarCantidad(v)
                m.confirmarCantidad(desde: doc0)
                await finDeEvento("cantidad del preset al \(v) %")
                let esperado = try? r0.conPreset("lc.vivid-pop", cantidad: v)
                let ok = esperado != nil && m.revelado == esperado && m.presetVigente?.cantidad == v
                exige(ok, "la cantidad al \(v) % no es el preset sobre la foto de antes: contraste \(m.valorDocumento("light.contrast") ?? -1)")
                bien = bien && ok
            }
            m.undoManager?.undo()
            exige(m.presetVigente == nil, "tras deshacer, la cantidad se sigue ofreciendo")
            exige(await esperar { self.deslizadores == n0 } != nil, "tras deshacer, la cantidad sigue en la ventana (\(deslizadores) deslizadores, antes \(n0))")
            m.undoManager?.undo()
            m.undoManager?.undo()
            exige(m.documento == antes, "tres deshacer no vuelven a antes del preset")
            await miniaturasAlDia("preset_02", m)
            paso("preset_02", ["al_100_y_cantidad": bien, "segundos": Date().timeIntervalSince(tPreset)])
        } else { exige(false, "la p3 sin revelado de 0.2, o ya con el contraste del preset: el paso no distinguiría nada") }
    }

    // I13.3, E1: un carrete en Studio, de punta a punta: la hoja se rellena tecleando, se guarda con su botón, la de
    // editar trae lo guardado, un ISO que no es un número se dice y no se guarda, y borrar pide confirmación y deja la
    // foto suelta con su documento.
    private func seccionE1(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            m.espacio = .studio
            try? await Task.sleep(for: .milliseconds(300))
            let nuevoAppKit = pulsar("Nuevo carrete…", en: ventanaApp) { m.nuevoCarrete() }
            let hoja = await esperar(tope: 5) { self.camposHoja().count == 8 }
            exige(hoja != nil, "la hoja de un carrete nuevo no salió con sus 8 campos (hay \(camposHoja().count))")
            let valores = ["Carrete de prueba", "Kodak", "Tri-X 400", "400", "800", "D-76 1+1, 11 min", "2026-05", "En la FM2"]
            var tecleado = camposHoja().count == 8
            for (c, v) in zip(camposHoja(), valores) { tecleado = teclear(c, v) && tecleado }
            let h = m.hojaCarrete
            let borrador = h.map { [$0.nombre, $0.fabricante, $0.emulsion, $0.isoNominal, $0.isoExpuesto, $0.proceso, $0.fecha, $0.notas] }
            exige(tecleado && borrador == valores, "lo tecleado en la hoja no llegó al borrador: \(borrador ?? [])")
            let crearAppKit = pulsar("Crear", en: ventanaApp?.attachedSheet) { m.guardarHojaCarrete() }
            _ = await esperar(tope: 5) { m.hojaCarrete == nil && self.ventanaApp?.attachedSheet == nil }
            let esperado = DatosCarrete(name: valores[0], manufacturer: "Kodak", emulsion: "Tri-X 400", iso_nominal: 400,
                                        iso_exposed: 800, process: valores[5], shot_date: "2026-05", notes: valores[7])
            let datos = { (c: Carrete) in
                DatosCarrete(name: c.name, manufacturer: c.manufacturer, emulsion: c.emulsion, iso_nominal: c.iso_nominal,
                             iso_exposed: c.iso_exposed, process: c.process, shot_date: c.shot_date, notes: c.notes)
            }
            let enMotor = ((try? lib?.carretes()) ?? []).first { $0.name == valores[0] }
            exige(enMotor.map(datos) == esperado, "el carrete guardado no es lo tecleado: \(String(describing: enMotor))")
            exige(m.carretes.contains { $0.id == enMotor?.id }, "Studio no tiene el carrete nuevo")
            let docAntes = try? lib?.documento(foto: neg.id)
            if let c = enMotor { _ = try? lib?.colocar(foto: neg.id, carrete: c.id) }
            m.recargarBiblioteca()
            exige(m.fotos(deCarrete: enMotor?.id).map(\.id) == [neg.id], "el carrete no enseña la foto que tiene")

            // El menú «⋯» del carrete, abierto de verdad: en Studio, con un solo carrete, es el único desplegable.
            try? await Task.sleep(for: .milliseconds(300))
            let menuCarrete = { self.controles().compactMap { $0 as? NSPopUpButton }.first }
            let editarMenu = menuCarrete().map { ElectorMenu($0, "Editar el carrete…").abrirYElegir() } ?? false
            exige(editarMenu, "el menú del carrete no tiene «Editar el carrete…» (o no está)")
            _ = await esperar(tope: 5) { self.camposHoja().count == 8 && self.camposHoja()[0].stringValue == valores[0] }
            let leidos = camposHoja().map(\.stringValue)
            exige(leidos == valores, "la hoja de editar no trae lo guardado: \(leidos)")
            if camposHoja().count == 8 { _ = teclear(camposHoja()[3], "cuatrocientos") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarHojaCarrete() }
            _ = await esperar(tope: 3) { m.hojaCarrete?.error != nil }
            let error = m.hojaCarrete?.error ?? "-"
            exige(error.contains("ISO nominal") && error.contains("cuatrocientos"), "un ISO que no es un número no se dijo: \(error)")
            exige(((try? lib?.carretes()) ?? []).first { $0.id == enMotor?.id }?.iso_nominal == 400, "un ISO rechazado cambió el carrete")
            if camposHoja().count == 8 { _ = teclear(camposHoja()[3], "400"); _ = teclear(camposHoja()[2], "HP5 Plus") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarHojaCarrete() }
            _ = await esperar(tope: 5) { m.hojaCarrete == nil && self.ventanaApp?.attachedSheet == nil }
            exige(((try? lib?.carretes()) ?? []).first { $0.id == enMotor?.id }?.emulsion == "HP5 Plus", "editar el carrete no se guardó")
            await capturar("17_carretes")

            try? await Task.sleep(for: .milliseconds(300))
            let borrarMenu = menuCarrete().map { ElectorMenu($0, "Borrar el carrete…").abrirYElegir() } ?? false
            exige(borrarMenu, "el menú del carrete no tiene «Borrar el carrete…» (o no está)")
            let dialogo = await esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil }
            exige(dialogo != nil, "borrar un carrete no pidió confirmación")
            exige(((try? lib?.carretes()) ?? []).contains { $0.id == enMotor?.id }, "el carrete se borró antes de confirmar")
            let borrarAppKit = pulsar("Borrar el carrete", en: ventanaApp?.attachedSheet) {
                if let c = m.carreteABorrar { m.borrarCarrete(c) }
            }
            _ = await esperar(tope: 5) { m.carretes.isEmpty && self.ventanaApp?.attachedSheet == nil }
            let suelta = ((try? lib?.fotos()) ?? []).first { $0.id == neg.id }
            exige(((try? lib?.carretes()) ?? []).isEmpty, "el carrete no se borró")
            exige(suelta != nil && suelta?.roll_id == nil && suelta?.number == nil, "la foto del carrete borrado no quedó suelta")
            exige((try? lib?.documento(foto: neg.id)) == docAntes, "borrar el carrete cambió el documento de su foto")
            exige(m.fotos(deCarrete: nil).contains { $0.id == neg.id }, "Studio no enseña suelta la foto del carrete borrado")
            await miniaturasAlDia("carretes_03", m)
            paso("carretes_03", ["hoja_tecleada": tecleado, "nuevo_por_appkit": nuevoAppKit, "crear_por_appkit": crearAppKit, "borrar_por_appkit": borrarAppKit,
                                 "iso_no_numero": error])
        }
    }

    // I13.3, E2: fotogramas numerados. Elegir con ⌘ y ⇧ en Studio, meter las elegidas en un carrete por la barra de
    // menús (toman los números siguientes en el orden de Studio), cambiar un número en su hoja (uno repetido se dice y no
    // cambia nada) y sacar una del carrete.
    private func seccionE2(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            m.espacio = .studio
            let rollo = try? lib?.crearCarrete(DatosCarrete(name: "Rollo E2"))
            m.recargarBiblioteca()
            let sueltas = m.fotos(deCarrete: nil).map(\.id)
            exige(sueltas.count == 3 && rollo != nil, "E2 empieza con 3 fotos sueltas y un carrete (hay \(sueltas.count))")
            await m.pulsar(sueltas[0], [])
            await m.pulsar(sueltas[2], .shift)
            let tramo = m.elegidas == Set(sueltas) && m.seleccion == sueltas[0]
            await m.pulsar(sueltas[1], .command)
            let quitada = m.elegidas == [sueltas[0], sueltas[2]] && m.seleccion == sueltas[0]
            await m.pulsar(sueltas[1], .command)
            let anadida = m.elegidas == Set(sueltas) && m.seleccion == sueltas[1]
            exige(tramo && quitada && anadida, "elegir con ⇧ y ⌘: tramo \(tramo), quitar \(quitada), añadir \(anadida)")
            // SwiftUI pone al día la barra de menús en una vuelta posterior del bucle: se espera a que la opción esté activa.
            let barra = await esperar(tope: 3) { self.activaEnMenus(["Foto", "Mover al carrete", "Rollo E2"]) == true }
            exige(activaEnMenus(["Foto", "Sacar del carrete"]) == false, "«Sacar del carrete» activo sin ninguna foto en un carrete")
            let movidas = barra != nil && elegirEnMenus(["Foto", "Mover al carrete", "Rollo E2"])
            exige(movidas, "la barra de menús no tiene «Foto ▸ Mover al carrete ▸ Rollo E2» activo: \(describirMenu("Foto"))")
            let enRollo = ((try? lib?.fotos(carrete: rollo?.id)) ?? []).map { [$0.id, $0.number ?? -1] }
            exige(enRollo == sueltas.enumerated().map { [$0.element, Int64($0.offset + 1)] },
                  "las elegidas no entraron con los números 1, 2, 3 en el orden de Studio: \(enRollo)")
            exige(m.fotos(deCarrete: rollo?.id).map(\.id) == sueltas && m.fotos(deCarrete: nil).isEmpty, "Studio no enseña el carrete lleno")
            // Otra vez al mismo carrete: las que ya están no cambian de número.
            _ = elegirEnMenus(["Foto", "Mover al carrete", "Rollo E2"])
            exige(((try? lib?.fotos(carrete: rollo?.id)) ?? []).map(\.number) == [1, 2, 3], "mover otra vez al mismo carrete cambió los números")

            // El número: la activa es la segunda; el 1 ya está, se dice y no cambia nada; el 7 la lleva al final.
            await m.pulsar(sueltas[1], [])
            _ = await esperar(tope: 3) { self.activaEnMenus(["Foto", "Número del fotograma…"]) == true }
            let pedido = elegirEnMenus(["Foto", "Número del fotograma…"])
            _ = await esperar(tope: 5) { self.camposHoja().count == 1 }
            exige(pedido && camposHoja().first?.stringValue == "2", "la hoja del número no salió con el 2 (\(camposHoja().map(\.stringValue)))")
            // ⌘A con la hoja abierta. La tecla la atiende «Seleccionar todo» de la barra (acción `selectAll:` sin destino), que
            // baja por la cadena de la ventana clave: con la hoja delante, su campo elige su texto. El arnés no puede hacer clave
            // la hoja (la app no es la activa), así que esa cadena se recorre desde el campo; y la tecla, que entonces llega al
            // delegado, no puede tocar las fotos de detrás.
            if let c = camposHoja().first, let hoja = ventanaApp?.attachedSheet {
                let antesElegidas = m.elegidas
                let item = itemConTecla("a", en: NSApp.mainMenu)
                _ = hoja.makeFirstResponder(c)
                (c.currentEditor() as? NSTextView)?.setSelectedRange(NSRange(location: 0, length: 0))
                let enCampo = hoja.firstResponder?.tryToPerform(#selector(NSResponder.selectAll(_:)), with: nil) ?? false
                let rango = (c.currentEditor() as? NSTextView)?.selectedRange()
                let atendida = teclaCmdA(en: hoja)
                exige(item?.action == #selector(NSResponder.selectAll(_:)) && item?.target == nil,
                      "⌘A de la barra no es «selectAll:» sin destino: \(item.map { "\($0.title) \(String(describing: $0.action))" } ?? "ninguno")")
                exige(enCampo && rango?.length == c.stringValue.count, "⌘A en el campo no eligió su texto (\(enCampo), \(rango?.length ?? -1))")
                exige(atendida && m.elegidas == antesElegidas, "⌘A con la hoja abierta cambió las fotos elegidas: \(antesElegidas.count)→\(m.elegidas.count)")
            }
            if let c = camposHoja().first { _ = teclear(c, "siete") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarNumero() }
            _ = await esperar(tope: 3) { m.hojaNumero?.error != nil }
            exige(m.hojaNumero?.error?.contains("«siete» no lo es") == true, "un número que no es un entero no se dijo: \(m.hojaNumero?.error ?? "-")")
            m.hojaNumero?.error = nil
            if let c = camposHoja().first { _ = teclear(c, "1") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarNumero() }
            _ = await esperar(tope: 3) { m.hojaNumero?.error != nil }
            let repetido = m.hojaNumero?.error ?? "-"
            exige(repetido.contains("ya tiene un fotograma 1"), "un número repetido no se dijo: \(repetido)")
            exige(((try? lib?.fotos(carrete: rollo?.id)) ?? []).map(\.number) == [1, 2, 3], "un número repetido cambió los números")
            if let c = camposHoja().first { _ = teclear(c, "7") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarNumero() }
            _ = await esperar(tope: 5) { m.hojaNumero == nil && self.ventanaApp?.attachedSheet == nil }
            let orden = m.fotos(deCarrete: rollo?.id).map { [$0.id, $0.number ?? -1] }
            exige(orden == [[sueltas[0], 1], [sueltas[2], 3], [sueltas[1], 7]], "con el 7, el orden no es el del número: \(orden)")
            await capturar("18_fotogramas")

            // Sacar del carrete la activa: las demás no cambian.
            _ = await esperar(tope: 3) { self.activaEnMenus(["Foto", "Sacar del carrete"]) == true }
            let sacada = elegirEnMenus(["Foto", "Sacar del carrete"])
            let quedan = ((try? lib?.fotos(carrete: rollo?.id)) ?? []).map { [$0.id, $0.number ?? -1] }
            exige(sacada && quedan == [[sueltas[0], 1], [sueltas[2], 3]], "sacar del carrete: \(sacada), quedan \(quedan)")
            exige(m.fotos(deCarrete: nil).map(\.id) == [sueltas[1]], "la foto sacada no está entre las sueltas")
            await miniaturasAlDia("fotogramas_03", m)
            paso("fotogramas_03", ["elegir": tramo && quitada && anadida, "repetido": repetido, "orden": orden.map { $0[1] }])
            if let r = rollo { try? lib?.borrarCarrete(r.id) }
            m.recargarBiblioteca()
        }
    }

    // I13.3, E3: sincronizar ajustes de la activa a las elegidas, en un paso de deshacer que sobrevive a cambiar de foto
    // y que no pisa lo editado después. El diferencial: cada foto queda como al pegarle a ella sola (`pegando` de D3).
    private func seccionE3(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            await m.pulsar(jpg.id, [])
            if m.edicion != nil { m.pasarARevelado02() }
            await m.pulsar(p3.id, [])
            ventanaApp?.makeKeyAndOrderFront(nil)
            _ = ventanaApp?.makeFirstResponder(nil)
            let todas = teclaCmdA(en: ventanaApp)
            exige(todas && m.elegidas == [p3.id, jpg.id, neg.id] && m.seleccion == p3.id,
                  "⌘A no eligió las tres con la p3 activa (\(todas), \(m.elegidas.count), activa \(m.seleccion ?? -1))")
            let doc = { (id: Int64) in (try? lib?.documento(foto: id)) ?? nil }
            let antesP3 = doc(p3.id), antesJ = doc(jpg.id), antesN = doc(neg.id)
            // Todos los grupos menos la luz: la exposición de la p3 (1) no viaja y su temperatura sí.
            let grupos = Modelo.grupos.map(\.id).filter { $0 != "light" }
            exige(grupos.count == Modelo.grupos.count - 1, "no hay un grupo «light» que dejar fuera: \(Modelo.grupos.map(\.id))")
            m.gruposElegidos = Set(grupos)
            var espJ: Documento?, espN: Documento?, sinConvN = false
            if let o = m.revelado, case let .proceso2(dj)? = antesJ, case let .proceso2(dn)? = antesN,
               let rj = try? dj.pegando(o, grupos: grupos), let rn = try? dn.pegando(o, grupos: grupos) {
                espJ = .proceso2(rj.documento); espN = .proceso2(rn.documento); sinConvN = rn.conversionSinPegar
            }
            exige(espJ != nil && espN != nil && espJ != antesJ && espN != antesN && sinConvN,
                  "el diferencial no distinguiría nada (la jpg y el negativo, sin un 0.2 distinto de la p3)")
            let edicion = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Sincronizar ajustes…" } == true }?.title ?? "-"
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, "Sincronizar ajustes…"]) == true }
            m.ultimaSincronizacion = nil
            let pedido = elegirEnMenus([edicion, "Sincronizar ajustes…"])
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil }
            exige(pedido && m.sincronizando && ventanaApp?.attachedSheet != nil,
                  "«\(edicion) ▸ Sincronizar ajustes…» no abrió la hoja (elegida \(pedido), modo \(m.sincronizando), hoja \(ventanaApp?.attachedSheet != nil))")
            await capturar("19_sincronizar")
            let porAppKit = pulsar("Sincronizar", en: ventanaApp?.attachedSheet) { m.sincronizar() }
            _ = await esperar(tope: 5) { m.ultimaSincronizacion != nil }
            await finDeEvento("sincronizar")
            exige(doc(jpg.id) == espJ && doc(neg.id) == espN, "sincronizar no dejó lo mismo que pegar a cada una sola")
            await miniaturasAlDia("sincronizar", m)
            let expJ = { (d: Documento?) -> Double? in if case let .proceso2(r)? = d { try? r.valor("light.exposure") } else { nil } }
            exige(expJ(antesJ) != nil && expJ(antesJ) != valorEnBiblioteca(lib, p3.id, "light.exposure")
                  && valorEnBiblioteca(lib, jpg.id, "light.exposure") == expJ(antesJ),
                  "la luz viajó sin estar marcada: exposición de la jpg \(expJ(antesJ) ?? -1) → \(valorEnBiblioteca(lib, jpg.id, "light.exposure") ?? -1)")
            exige(doc(p3.id) == antesP3, "sincronizar cambió la foto de origen")
            exige(Set(m.ultimaSincronizacion?.cambiadas ?? []) == [jpg.id, neg.id], "cambiadas: \(m.ultimaSincronizacion?.cambiadas ?? [])")
            let dicho = m.aviso ?? "-"
            exige(dicho.contains("conversión del negativo no se pegó en \(neg.nombre)"), "no se dijo que la conversión no viajó: \(dicho)")
            await cerrarAviso(m)
            exige(m.undoManager?.undoActionName == "Sincronizar ajustes", "deshacer no ofrece «Sincronizar ajustes»: \(m.undoManager?.undoActionName ?? "-")")
            m.undoManager?.undo()
            exige(doc(jpg.id) == antesJ && doc(neg.id) == antesN, "deshacer no devolvió las dos fotos a antes")
            await miniaturasAlDia("deshacer la sincronización", m)
            m.undoManager?.redo()
            exige(doc(jpg.id) == espJ && doc(neg.id) == espN, "rehacer no las volvió a sincronizar")
            // Tras cambiar de foto (que vacía el deshacer de la foto), sigue: y la activa, si es una de ellas, se relee.
            await m.pulsar(jpg.id, [])
            m.undoManager?.undo()
            exige(doc(jpg.id) == antesJ && doc(neg.id) == antesN && m.documento == antesJ, "deshacer tras cambiar de foto")
            m.undoManager?.redo()
            exige(doc(jpg.id) == espJ && m.documento == espJ, "rehacer tras cambiar de foto")
            // Lo editado después no se pisa: la jpg cambia, y deshacer la sincronización la salta y lo dice.
            if case let .proceso2(r) = m.documento, let otro = try? r.fijando("light.exposure", 0.5) {
                m.confirmar(.proceso2(otro), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exposición tras sincronizar")
            }
            let editada = doc(jpg.id)
            await m.pulsar(p3.id, [])
            m.undoManager?.undo()
            exige(doc(jpg.id) == editada && doc(neg.id) == antesN, "deshacer pisó lo editado después, o no deshizo el negativo")
            exige(m.ultimaSincronizacion?.saltadas == [jpg.nombre] && (m.aviso ?? "").contains("no se pisa"),
                  "la foto editada después no se dijo: \(m.aviso ?? "-")")
            await cerrarAviso(m)
            await miniaturasAlDia("sincronizar_03", m)
            paso("sincronizar_03", ["seleccionar_todo": todas, "sincronizar_por_appkit": porAppKit, "aviso": dicho])
        }
    }

    // I13.3, E4: la interpretación del carrete, por la barra de menús. El negativo la comparte; la jpg la sigue y la toma
    // (el resto de su documento, igual); la p3 es una excepción y no cambia; un cambio del negativo compartido otra vez
    // llega a la que sigue y no a la excepción; la miniatura de la que sigue cambia; dejar de compartir no cambia nada a
    // la vista. Al acabar, se deja la biblioteca como estaba.
    private func seccionE4(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            let inicioE4 = Date()
            // Con el Darkroom delante, como lo usa la persona. Hasta T020 iba con Studio: cada cambio de foto paraba el hilo
            // principal ~3 s maquetando el inspector de 0.2 (DT055).
            m.espacio = .darkroom
            let rollo = try? lib?.crearCarrete(DatosCarrete(name: "Rollo E4"))
            for f in [neg, p3, jpg] { _ = try? lib?.colocar(foto: f.id, carrete: rollo?.id) }
            m.recargarBiblioteca()
            let doc = { (id: Int64) in (try? lib?.documento(foto: id)) ?? nil }
            let partes = { (d: Documento?) -> (i: NSDictionary?, resto: NSDictionary?) in
                guard case let .proceso2(r)? = d,
                      var o = (try? JSONSerialization.jsonObject(with: Data(r.json().utf8))) as? [String: Any] else { return (nil, nil) }
                let i = o.removeValue(forKey: "interpretation")
                return (i as? NSDictionary, o as NSDictionary)
            }
            let origen: [Int64: Documento?] = [neg.id: doc(neg.id), p3.id: doc(p3.id), jpg.id: doc(jpg.id)]
            let compartir = ["Foto", "Compartir la interpretación con el carrete"], seguir = ["Foto", "Seguir la interpretación del carrete"]
            let excepcion = ["Foto", "Hacer una excepción del carrete"], dejar = ["Foto", "Dejar de compartir la interpretación"]
            func elegir(_ ruta: [String]) async -> Bool {
                _ = await esperar(tope: 3) { self.activaEnMenus(ruta) == true }
                return elegirEnMenus(ruta)
            }
            func cambiarTono(_ id: String?) async -> String {
                guard case let .proceso2(r) = m.documento else { return "la activa no es de 0.2" }
                guard let id else { return "sin tono" }
                do {
                    let n = try r.conAvanzado(true).conTono(id)
                    if n == r { return "el tono \(id) no cambia el documento" }
                    m.confirmar(.proceso2(n), desde: m.documento, nombre: "Tono")
                    await finDeEvento("tono E4")
                    return "ok \(id)"
                } catch { return "\(error)" }
            }

            await m.pulsar(neg.id, [])
            exige(activaEnMenus(seguir) == false && activaEnMenus(dejar) == false, "con el carrete sin compartir, «Seguir» o «Dejar» activos")
            let compartida = await elegir(compartir)
            exige(compartida && m.carreteComparte && m.activaSigueCarrete && rollo.map { m.compartidas[$0.id] } == "negative_bw",
                  "compartir: \(compartida), comparte \(m.carreteComparte), la sigue \(m.activaSigueCarrete)")
            exige(doc(neg.id) == origen[neg.id] ?? nil, "compartir cambió la foto de la que se compartió")
            exige(doc(jpg.id) == origen[jpg.id] ?? nil && doc(p3.id) == origen[p3.id] ?? nil, "compartir cambió las que no la siguen")

            await m.pulsar(jpg.id, [])
            let miniJ = bytes(m.miniaturas[jpg.id])
            let seguida = await elegir(seguir)
            var pJ0 = partes(origen[jpg.id] ?? nil)
            exige(seguida && m.activaSigueCarrete && m.siguen[jpg.id] == true, "seguir al carrete: \(seguida), \(m.activaSigueCarrete)")
            exige(partes(doc(jpg.id)).i == partes(doc(neg.id)).i && partes(doc(jpg.id)).resto == pJ0.resto,
                  "al seguir, la jpg no tomó la interpretación del carrete, o cambió su revelado")
            exige(m.documento == doc(jpg.id), "la activa no se releyó al seguir al carrete")
            exige(await esperar(tope: 10) { self.bytes(m.miniaturas[jpg.id]) != nil && self.bytes(m.miniaturas[jpg.id]) != miniJ } != nil,
                  "la miniatura de la que sigue no cambió al seguir")
            await miniaturasAlDia("seguir al carrete", m)
            // Un cambio del revelado (la luz, no la interpretación) en una que sigue no la separa del carrete.
            if case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", 0.7) {
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exposición E4")
            }
            exige(m.activaSigueCarrete && m.aviso == nil && valorEnBiblioteca(lib, jpg.id, "light.exposure") == 0.7,
                  "cambiar la luz de una que sigue la separó del carrete o no se guardó (\(m.activaSigueCarrete), \(m.aviso ?? "-"))")
            pJ0 = partes(doc(jpg.id))

            await m.pulsar(neg.id, [])
            let iN = partes(doc(neg.id)).i
            let tono1 = await cambiarTono(Modelo.tonos.last(where: { $0.id != "" })?.id)
            exige(partes(doc(neg.id)).i != iN, "el tono no cambió la interpretación del negativo (\(tono1); \(Modelo.tonos.map(\.id)))")
            // El negativo seguía al carrete: cambiar su interpretación lo hace excepción (DT035), y se dice.
            exige(!m.activaSigueCarrete && m.siguen[neg.id] == false && (m.aviso ?? "").contains("es una excepción"),
                  "cambiar la interpretación de una que sigue: sigue \(m.activaSigueCarrete), aviso \(m.aviso ?? "-")")
            await cerrarAviso(m)
            let miniJ2 = bytes(m.miniaturas[jpg.id]), p3Antes = doc(p3.id)
            let otraVez = await elegir(compartir)
            exige(m.activaSigueCarrete, "compartir la de una excepción no la hizo seguir")
            exige(otraVez && partes(doc(jpg.id)).i == partes(doc(neg.id)).i && partes(doc(jpg.id)).resto == pJ0.resto,
                  "compartir otra vez no llegó a la que sigue")
            exige(doc(p3.id) == p3Antes, "compartir cambió la excepción")
            exige(await esperar(tope: 10) { self.bytes(m.miniaturas[jpg.id]) != nil && self.bytes(m.miniaturas[jpg.id]) != miniJ2 } != nil,
                  "la miniatura de la que sigue no cambió al compartir otra vez")
            await miniaturasAlDia("compartir otra vez con el carrete", m)
            try? await Task.sleep(for: .milliseconds(800))  // sólo para la imagen; no juzga nada
            await capturar("20_carrete")

            // DT105: deshacer lo que separó una foto de su carrete la devuelve, y rehacerlo la separa: la activa y una sincronizada.
            let (nSigue, jSigue, gruposDeAntes) = (doc(neg.id), doc(jpg.id), m.gruposElegidos)
            let tono3 = await cambiarTono(Modelo.tonos.first(where: { $0.id != "" })?.id)
            let nAparte = doc(neg.id)
            exige(tono3.hasPrefix("ok") && !m.activaSigueCarrete && nAparte != nSigue, "el tercer tono: \(tono3)")
            await cerrarAviso(m)
            m.undoManager?.undo()
            await finDeEvento("deshacer el tono E4")
            exige(m.activaSigueCarrete && m.siguen[neg.id] == true && doc(neg.id) == nSigue && m.aviso == nil,
                  "deshacer el tono: sigue \(m.activaSigueCarrete), documento de antes \(doc(neg.id) == nSigue), aviso \(m.aviso ?? "-")")
            m.undoManager?.redo()
            await finDeEvento("rehacer el tono E4")
            exige(!m.activaSigueCarrete && doc(neg.id) == nAparte, "rehacer el tono no la separa otra vez")
            await cerrarAviso(m)
            (m.elegidas, m.gruposElegidos, m.ultimaSincronizacion) = ([neg.id, jpg.id], ["convertNegative", "negativeMeasurement"], nil)
            m.sincronizar()
            await finDeEvento("sincronizar la conversión en una que sigue")
            let jAparte = doc(jpg.id)
            exige(m.ultimaSincronizacion?.excepciones == [jpg.nombre] && m.ultimaSincronizacion?.fallos == [] && m.siguen[jpg.id] == false
                  && partes(jAparte).i == partes(nAparte).i && (m.aviso ?? "").contains("ahora tienen la suya: \(jpg.nombre)"),
                  "sincronizar en una que sigue: \(String(describing: m.ultimaSincronizacion)), aviso \(m.aviso ?? "-")")
            await cerrarAviso(m)
            for vuelta in 1...2 {
                m.undoManager?.undo()
                await finDeEvento("deshacer la conversión sincronizada")
                exige(m.siguen[jpg.id] == true && doc(jpg.id) == jSigue && m.aviso == nil, "deshacer (\(vuelta)) no devuelve la jpg a su carrete")
                guard vuelta == 1 else { break }
                m.undoManager?.redo()
                await finDeEvento("rehacer la conversión sincronizada")
                exige(m.siguen[jpg.id] == false && doc(jpg.id) == jAparte, "rehacer no la separa otra vez")
                await cerrarAviso(m)
            }
            m.undoManager?.undo()
            await finDeEvento("deshacer otra vez el tono E4")
            exige(m.activaSigueCarrete && doc(neg.id) == nSigue, "deshacer otra vez el tono no la devuelve")
            m.gruposElegidos = gruposDeAntes

            await m.pulsar(jpg.id, [])
            let jAntes = doc(jpg.id)
            let hecha = await elegir(excepcion)
            exige(hecha && !m.activaSigueCarrete && m.siguen[jpg.id] == false && doc(jpg.id) == jAntes, "hacer excepción cambió la foto o no la hizo")
            await m.pulsar(neg.id, [])
            let tono2 = await cambiarTono(Modelo.tonos.first(where: { $0.id != "" })?.id)
            exige(tono2.hasPrefix("ok"), "el segundo tono: \(tono2)")
            await cerrarAviso(m)
            _ = await elegir(compartir)
            exige(doc(jpg.id) == jAntes && partes(doc(neg.id)).i != partes(jAntes).i, "compartir llegó a una excepción")
            await m.pulsar(jpg.id, [])
            // Un paso de la foto antes de volver a seguir: seguir cambia su documento por fuera de ese deshacer, así que el
            // paso se vacía (deshacerlo guardaría el documento de antes, DT008).
            if case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", 0.3) {
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exposición antes de seguir")
            }
            exige(m.undoManager?.undoActionName == "Exposición", "la exposición de la excepción no dejó su paso")
            let vuelta = await elegir(seguir)
            exige(vuelta && partes(doc(jpg.id)).i == partes(doc(neg.id)).i, "volver a seguir no le puso la del carrete")
            exige(m.undoManager?.undoActionName != "Exposición", "tras volver a seguir, deshacer aún ofrece la exposición de antes")

            let todas = [neg, p3, jpg].map { doc($0.id) }
            let dejada = await elegir(dejar)
            exige(dejada && !m.carreteComparte && [neg, p3, jpg].allSatisfy { m.siguen[$0.id] == false } && [neg, p3, jpg].map { doc($0.id) } == todas,
                  "dejar de compartir: \(dejada), comparte \(m.carreteComparte), siguen \(m.siguen)")
            await miniaturasAlDia("carrete_interpretacion_03", m)
            paso("carrete_interpretacion_03", ["compartir": compartida, "seguir": seguida, "excepcion": hecha, "dejar": dejada,
                                               "segundos": Date().timeIntervalSince(inicioE4)])

            if let r = rollo { try? lib?.borrarCarrete(r.id) }
            for (id, d) in origen { if let d { try? lib?.guardar(d, foto: id) } }
            m.recargarBiblioteca()
            m.releerDocumento()
            m.rehacerMiniaturas(Array(origen.keys))  // restaurado por fuera del modelo
        }
    }

    // I13.3, E5: las versiones, por la barra de menús y sus hojas. Una nueva es copia de la actual y pasa a ser la actual;
    // editarla no cambia la de origen; elegir otra no cambia ningún documento; un nombre repetido se dice en la hoja y no
    // cambia nada; si sigue o no al carrete es de cada versión; la actual no se borra y se dice; borrar otra pide
    // confirmación y no cambia lo que se ve. Al acabar, la biblioteca como estaba.
    private func seccionE5(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            let inicioE5 = Date()
            m.espacio = .darkroom  // como lo usa la persona; hasta T020 (DT055), con Studio
            await m.pulsar(p3.id, [])
            let versiones = { (try? lib?.versiones(foto: p3.id)) ?? [] }
            let docVersion = { (id: Int64?) -> Documento? in id.flatMap { try? lib?.documento(version: $0) } }
            let antes = versiones()
            let base = m.versionActual
            let dOrigen = docVersion(base?.id)
            // Un cambio en la de origen, para que haya algo que deshacer al crear la nueva.
            if case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", 0.35) {
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exposición E5 origen")
            }
            let dBase = docVersion(base?.id)
            exige(base != nil && dBase != nil && dBase == m.documento && dBase != dOrigen && m.undoManager?.canUndo == true,
                  "la p3 no tiene una versión actual con su documento, o el cambio de antes no se guardó")
            func elegir(_ ruta: [String]) async -> Bool {
                _ = await esperar(tope: 3) { self.activaEnMenus(ruta) == true }
                return elegirEnMenus(ruta)
            }
            func hojaAbierta() async -> Bool {
                await esperar(tope: 5) { m.hojaVersion != nil && self.ventanaApp?.attachedSheet != nil } != nil
            }
            func hojaCerrada() async -> Bool {
                await esperar(tope: 5) { m.hojaVersion == nil && self.ventanaApp?.attachedSheet == nil } != nil
            }

            // Nueva: copia de la actual, y pasa a ser la actual.
            let pedida = await elegir(["Foto", "Versión", "Nueva versión…"])
            let abierta = await hojaAbierta()
            let propuesto = m.hojaVersion?.texto ?? "-"
            exige(pedida && abierta && propuesto.hasPrefix("Versión ") && !antes.map(\.name).contains(propuesto),
                  "«Nueva versión…»: \(pedida), hoja \(abierta), nombre propuesto «\(propuesto)» (ya hay \(antes.map(\.name)))")
            if let c = camposHoja().first { _ = teclear(c, "Prueba E5") }
            let crearAppKit = pulsar("Crear", en: ventanaApp?.attachedSheet) { m.guardarHojaVersion() }
            let cerradaC = await hojaCerrada()
            exige(cerradaC, "crear la versión no cerró la hoja: \(m.hojaVersion?.error ?? "-")")
            let prueba = versiones().first { $0.name == "Prueba E5" }
            exige(prueba?.current == true && versiones().count == antes.count + 1, "la nueva no está o no es la actual: \(versiones().map(\.name))")
            exige(docVersion(prueba?.id) == dBase && m.documento == dBase && m.versionActual?.id == prueba?.id,
                  "la nueva no es copia de la actual, o la app no pasó a ella")
            exige(m.undoManager?.canUndo == false, "crear una versión no vació el deshacer de la foto: ⌘Z escribiría en la nueva lo de la otra")

            // Editar la nueva no cambia la de origen.
            if case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", 0.45) {
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exposición E5")
            }
            let dPrueba = docVersion(prueba?.id)
            exige(dPrueba != nil && dPrueba != dBase && docVersion(base?.id) == dBase, "editar la nueva no se guardó en ella, o cambió la de origen")
            await miniaturasAlDia("editar la versión nueva", m)

            // Elegir la de origen: se ve la suya, y ningún documento cambia.
            let vuelta = await elegir(["Foto", "Versión", base?.name ?? "-"])
            _ = await esperar(tope: 5) { m.versionActual?.id == base?.id }
            exige(vuelta && m.versionActual?.id == base?.id && m.documento == dBase, "elegir la de origen: \(vuelta), actual \(m.versionActual?.name ?? "-")")
            exige(docVersion(prueba?.id) == dPrueba && docVersion(base?.id) == dBase, "elegir otra versión cambió algún documento")
            await miniaturasAlDia("elegir otra versión", m)

            // Renombrar: un nombre repetido se dice en la hoja y no cambia nada; uno libre, sí.
            let renombrar = await elegir(["Foto", "Versión", "Renombrar la versión…"])
            let abiertaR = await hojaAbierta()
            exige(renombrar && abiertaR && m.hojaVersion?.texto == base?.name, "«Renombrar la versión…» no abrió la hoja con su nombre")
            if let c = camposHoja().first { _ = teclear(c, "Prueba E5") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarHojaVersion() }
            _ = await esperar(tope: 3) { m.hojaVersion?.error != nil }
            let repetido = m.hojaVersion?.error ?? "-"
            exige(repetido.contains("ya tiene una versión «Prueba E5»"), "un nombre repetido no se dijo en la hoja: \(repetido)")
            await capturar("21_version_repetida")
            exige(versiones().map(\.name) == (antes + [prueba].compactMap { $0 }).map(\.name), "un nombre repetido cambió algún nombre: \(versiones().map(\.name))")
            if let c = camposHoja().first { _ = teclear(c, "Base E5") }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarHojaVersion() }
            let cerradaR = await hojaCerrada()
            exige(cerradaR, "renombrar no cerró la hoja: \(m.hojaVersion?.error ?? "-")")
            exige(versiones().first { $0.id == base?.id }?.name == "Base E5" && m.versionActual?.name == "Base E5",
                  "renombrar no llegó al motor o a la app: \(versiones().map(\.name)), \(m.versionActual?.name ?? "-")")
            exige(docVersion(base?.id) == dBase && docVersion(prueba?.id) == dPrueba, "renombrar cambió algún documento")
            try? await Task.sleep(for: .milliseconds(800))  // sólo para la imagen; no juzga nada
            await capturar("22_versiones")

            // Si sigue al carrete es de cada versión: Studio lo dice de la que se elige.
            let rollo = try? lib?.crearCarrete(DatosCarrete(name: "Rollo E5"))
            _ = try? lib?.colocar(foto: p3.id, carrete: rollo?.id)
            if let r = rollo, case let .proceso2(d)? = dBase {
                _ = try? lib?.compartirInterpretacion(carrete: r.id, de: d)
                if let b = base { _ = try? lib?.seguirCarrete(version: b.id, true) }
                if let v = prueba { _ = try? lib?.seguirCarrete(version: v.id, false) }
            }
            m.recargarBiblioteca()
            let siguenBase = m.siguen[p3.id]
            if let v = versiones().first(where: { $0.id == prueba?.id }) { m.elegirVersion(v) }
            let siguenPrueba = m.siguen[p3.id]
            if let v = versiones().first(where: { $0.id == base?.id }) { m.elegirVersion(v) }
            exige(siguenBase == true && siguenPrueba == false && m.siguen[p3.id] == true,
                  "Studio no dice si sigue al carrete la versión elegida: origen \(String(describing: siguenBase)), nueva \(String(describing: siguenPrueba))")
            if let r = rollo { try? lib?.borrarCarrete(r.id) }
            m.recargarBiblioteca()
            exige(docVersion(base?.id) == dBase && docVersion(prueba?.id) == dPrueba, "el carrete de la prueba cambió algún documento")

            // La actual no se borra, y se dice sin preguntar.
            let actual = await elegir(["Foto", "Versión", "Borrar una versión", "Base E5 (la actual)"])
            exige(actual && (m.aviso ?? "").contains("es la versión actual") && m.versionABorrar == nil && versiones().count == antes.count + 1,
                  "borrar la actual: \(actual), aviso \(m.aviso ?? "-"), quedan \(versiones().count)")
            await cerrarAviso(m)

            // Borrar otra: pide confirmación antes, y no cambia lo que se ve.
            let borrar = await elegir(["Foto", "Versión", "Borrar una versión", "Prueba E5"])
            let dialogo = await esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil && m.versionABorrar != nil }
            exige(borrar && dialogo != nil && m.versionABorrar?.id == prueba?.id, "borrar una versión no pidió confirmación")
            exige(versiones().contains { $0.id == prueba?.id }, "la versión se borró antes de confirmar")
            let borrarAppKit = pulsar("Borrar la versión", en: ventanaApp?.attachedSheet) { if let v = m.versionABorrar { m.borrarVersion(v) } }
            _ = await esperar(tope: 5) { m.versionABorrar == nil && self.ventanaApp?.attachedSheet == nil }
            exige(!versiones().contains { $0.id == prueba?.id } && m.versiones.map(\.id) == versiones().map(\.id),
                  "la versión no se borró, o la app no lo sabe: \(m.versiones.map(\.name))")
            exige(m.versionActual?.id == base?.id && m.documento == dBase && docVersion(base?.id) == dBase, "borrar otra cambió la actual")
            await miniaturasAlDia("versiones_03", m)
            paso("versiones_03", ["crear_por_appkit": crearAppKit, "borrar_por_appkit": borrarAppKit, "repetido": repetido,
                                  "segundos": Date().timeIntervalSince(inicioE5)])

            if let b = base { _ = try? lib?.renombrarVersion(b.id, nombre: b.name) }
            if let d = dOrigen { try? lib?.guardar(d, foto: p3.id) }
            m.rehacerMiniaturas([p3.id])  // restaurado por fuera del modelo
            for v in versiones() where !antes.contains(where: { $0.id == v.id }) && !v.current { try? lib?.borrarVersion(v.id) }
            m.releerVersiones()
            m.releerDocumento()
        }
    }

    // I13.3, E7: la barra lateral por carretes (§7.1) y sincronizar por carrete (§7.2). La p3 y la jpg en un carrete y el
    // negativo suelto: la barra, en el orden de Studio con un grupo por carrete y las sueltas; elegir una fila de su tabla
    // elige su foto; «Edición ▸ Elegir las del carrete» elige las dos con la activa igual, y sincronizar llega a la jpg
    // (lo mismo que pegarle a ella sola) y no al negativo. Al acabar, como estaba.
    private func seccionE7(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            m.espacio = .studio
            let doc = { (id: Int64) in (try? lib?.documento(foto: id)) ?? nil }
            let rollo = try? lib?.crearCarrete(DatosCarrete(name: "Rollo E7"))
            for f in [p3, jpg] { _ = try? lib?.colocar(foto: f.id, carrete: rollo?.id) }
            m.recargarBiblioteca()
            let grupos = m.gruposBarra
            exige(grupos.map(\.titulo) == ["Rollo E7", "Sueltas"] && grupos.flatMap(\.fotos).map(\.id) == m.ordenStudio.map(\.id)
                  && grupos.last?.fotos.map(\.id) == [neg.id],
                  "la barra no va por carretes en el orden de Studio: \(grupos.map { "\($0.titulo): \($0.fotos.map(\.nombre))" })")
            // La tabla de la barra (la única de la ventana, medido el 18-dic: `SwiftUIOutlineListView`): una fila por foto y
            // una por cabecera de grupo, cabeceras con estilo de grupo.
            _ = await esperar(tope: 3) { self.controles().compactMap { $0 as? NSTableView }.first?.numberOfRows == 5 }
            let tabla = self.controles().compactMap { $0 as? NSTableView }.first
            let filas = tabla?.numberOfRows ?? -1
            let cabeceras = (0..<max(filas, 0)).filter { tabla?.rowView(atRow: $0, makeIfNecessary: true)?.isGroupRowStyle == true }
            exige(filas == 5 && cabeceras == [0, 3], "la tabla de la barra: \(filas) filas (5 = 3 fotos + 2 grupos), cabeceras en \(cabeceras) (en 0 y 3)")
            // Elegir una fila elige su foto: la 2 es el fotograma 2 del carrete (la jpg) y la 4, el negativo suelto.
            for (fila, foto) in [(2, jpg), (4, neg)] {
                tabla?.selectRowIndexes(IndexSet(integer: fila), byExtendingSelection: false)
                let elegida = await esperar(tope: 5) { m.seleccion == foto.id }
                exige(elegida != nil, "elegir la fila \(fila) de la barra no eligió \(foto.nombre) (activa: \(m.fotoSeleccionada?.nombre ?? "-"))")
            }
            await capturar("23_barra_carretes")
            // «Elegir sus fotos», del «⋯» del carrete en Studio, con el negativo suelto activo: la activa pasa a su primer fotograma
            // y se eligen las dos.
            try? await Task.sleep(for: .milliseconds(300))
            // El «⋯» del único carrete: el único desplegable de Studio (como en E1).
            let popups = self.controles().compactMap { $0 as? NSPopUpButton }
            let susFotos = popups.count == 1 && ElectorMenu(popups[0], "Elegir sus fotos").abrirYElegir()
            _ = await esperar(tope: 5) { m.seleccion == p3.id && m.elegidas == [p3.id, jpg.id] }
            exige(susFotos && m.seleccion == p3.id && m.elegidas == [p3.id, jpg.id],
                  "«⋯ ▸ Elegir sus fotos» (\(popups.count) desplegables): \(susFotos), activa \(m.fotoSeleccionada?.nombre ?? "-"), elegidas \(m.elegidas.sorted())")

            // Sincronizar por carrete: elegir las del carrete con la p3 activa, y sincronizar todos los grupos menos la luz.
            await m.pulsar(p3.id, [])
            // La jpg ya tiene lo de la p3 salvo la luz (E3 se lo sincronizó): una saturación nueva en la p3, para que haya algo
            // que llevar. Se restaura al acabar.
            let origenP = doc(p3.id)
            if case let .proceso2(r) = m.documento, let s = try? r.valor("color.saturation"),
               let otra = try? r.fijando("color.saturation", s == 17 ? 23 : 17) {
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Saturación")
                await finDeEvento("saturación E7")
            }
            let antesJ = doc(jpg.id), antesN = doc(neg.id), antesP = doc(p3.id)
            let edicion = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Elegir las del carrete" } == true }?.title ?? "-"
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, "Elegir las del carrete"]) == true }
            let delCarrete = elegirEnMenus([edicion, "Elegir las del carrete"])
            exige(delCarrete && m.elegidas == [p3.id, jpg.id] && m.seleccion == p3.id,
                  "«Elegir las del carrete»: \(delCarrete), elegidas \(m.elegidas.sorted()), activa \(m.seleccion ?? -1)")
            let gruposSinc = Modelo.grupos.map(\.id).filter { $0 != "light" }
            m.gruposElegidos = Set(gruposSinc)
            var espJ: Documento?
            if let o = m.revelado, case let .proceso2(dj)? = antesJ, let rj = try? dj.pegando(o, grupos: gruposSinc) { espJ = .proceso2(rj.documento) }
            exige(espJ != nil && espJ != antesJ, "el diferencial no distinguiría nada: pegar la p3 a la jpg no la cambia")
            m.ultimaSincronizacion = nil
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, "Sincronizar ajustes…"]) == true }
            let pedido = elegirEnMenus([edicion, "Sincronizar ajustes…"])
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil }
            _ = pulsar("Sincronizar", en: ventanaApp?.attachedSheet) { m.sincronizar() }
            _ = await esperar(tope: 5) { m.ultimaSincronizacion != nil && self.ventanaApp?.attachedSheet == nil }
            await finDeEvento("sincronizar por carrete")
            if m.aviso != nil { await cerrarAviso(m) }
            exige(pedido && doc(jpg.id) == espJ && doc(neg.id) == antesN && doc(p3.id) == antesP,
                  "sincronizar por carrete no llegó sólo a la del carrete (jpg cambiada \(doc(jpg.id) == espJ), suelta igual \(doc(neg.id) == antesN))")
            await miniaturasAlDia("sincronizar por carrete", m)
            m.undoManager?.undo()
            exige(doc(jpg.id) == antesJ, "deshacer la sincronización por carrete no devolvió la jpg")
            paso("barra_carretes_03", ["filas": filas, "cabeceras": cabeceras, "elegir_las_del_carrete": delCarrete])

            if let r = rollo { try? lib?.borrarCarrete(r.id) }
            if let d = origenP { try? lib?.guardar(d, foto: p3.id) }
            m.recargarBiblioteca()
            m.releerDocumento()
            m.rehacerMiniaturas([p3.id, jpg.id, neg.id])  // restaurado por fuera del modelo
        }
    }

    // I13.3, E6: la carrera de las miniaturas. Cambio, deshacer, rehacer y deshacer seguidos: cuatro miniaturas encargadas a la
    // vez, en paralelo, y la que queda tiene que ser la del último documento. Antes del encargo por foto, 4 de 10 vueltas
    // dejaban otra (medido dos veces el 18-dic); diez vueltas limpias con ese código saldrían menos de 1 vez de cada 100.
    // Acaba con el negativo como estaba (cada vuelta deshace lo suyo).
    private func seccionE6(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            m.espacio = .studio
            await m.pulsar(neg.id, [])
            var malas = 0, vueltas = 0
            for k in 0..<10 {
                guard case let .proceso2(r) = m.documento, let otra = try? r.fijando("light.exposure", 0.1 * Double(k + 1)) else { break }
                m.confirmar(.proceso2(otra), desde: m.documento, nombre: "Exposición")
                await finDeEvento("exp \(k)")
                m.undoManager?.undo()
                m.undoManager?.redo()
                m.undoManager?.undo()
                malas += await miniaturasAlDia("exp \(k)", m, tope: 3, solo: [neg.id], exigir: false) > 0 ? 1 : 0
                vueltas += 1
            }
            exige(vueltas == 10 && malas == 0, "E6, la carrera: \(malas) de \(vueltas) vueltas dejaron una miniatura de un documento de antes")
            paso("miniaturas_carrera_06", ["vueltas": vueltas, "malas": malas])
        }
        await miniaturasAlDia("al_final", m)
        paso("miniaturas_06", ["momentos": miniaturasComparadas.count, "comparadas": miniaturasComparadas.values.reduce(0, +)])
    }

    // I13.4, X6: la hoja de exportar, por el menú y sus controles de AppKit. Las tres fotos con una receta de fábrica
    // cambiada en la hoja (lado largo 200): tres ficheros con su tamaño, su formato y sus metadatos leídos del disco;
    // guardar, renombrar y borrar una receta propia por sus botones; y cancelar un lote desde la barra de la ventana.
    private func seccionX6(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            m.espacio = .studio
            await m.pulsar(p3.id, [])
            m.elegirTodas()
            let fotos3 = m.fotosElegidas
            let huellas = fotos3.map { try? Data(contentsOf: URL(fileURLWithPath: $0.path)) }
            let archivo = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Exportar…" } == true }?.title ?? "-"
            _ = await esperar(tope: 3) { self.activaEnMenus([archivo, "Exportar…"]) == true }
            let porMenu = elegirEnMenus([archivo, "Exportar…"])
            _ = await esperar(tope: 5) { m.hojaExportar != nil && self.ventanaApp?.attachedSheet != nil }
            exige(porMenu && m.hojaExportar?.soloLaActiva == false && m.hojaExportar?.receta.deFabrica == true,
                  "«\(archivo) ▸ Exportar…»: \(porMenu), hoja \(m.hojaExportar != nil), las elegidas \(m.hojaExportar?.soloLaActiva == false)")
            // Otra receta por su desplegable (el de arriba de la hoja, con el nombre de la elegida): sus campos llegan a la hoja.
            let recetaPop = { (nombre: String) in
                self.controlesDe(self.ventanaApp?.attachedSheet).compactMap { $0 as? NSPopUpButton }.first { $0.title == nombre }
            }
            let primera = m.hojaExportar?.recetas.first?.nombre ?? "-"
            if m.hojaExportar?.elegida != 0 { m.elegirRecetaExportacion(0) }
            _ = await esperar(tope: 3) { recetaPop(primera) != nil }
            let grandePop = recetaPop(primera).map { ElectorMenu($0, "JPEG grande").abrirYElegir() } ?? false
            _ = await esperar(tope: 3) { m.hojaExportar?.receta.nombre == "JPEG grande" }
            exige(grandePop && m.hojaExportar?.campos.tamano == nil && m.hojaExportar?.campos.calidad == 92,
                  "«JPEG grande» por el desplegable: \(grandePop), \(m.hojaExportar?.receta.nombre ?? "-"), \(String(describing: m.hojaExportar?.campos))")
            _ = await esperar(tope: 3) { recetaPop("JPEG grande") != nil }
            let vueltaPop = recetaPop("JPEG grande").map { ElectorMenu($0, primera).abrirYElegir() } ?? false
            _ = await esperar(tope: 3) { m.hojaExportar?.elegida == 0 }
            exige(vueltaPop && m.hojaExportar?.elegida == 0 && m.hojaExportar?.campos.tamano?.valor == 2048,
                  "la primera otra vez por el desplegable: \(vueltaPop), \(m.hojaExportar?.receta.nombre ?? "-")")
            // La primera de fábrica (JPEG, lado largo 2048) con el lado largo a 200, por la casilla y el campo de la hoja.
            if m.hojaExportar?.campos.tamano == nil { m.hojaExportar?.campos.tamano = .init() }
            let tamanoAppKit = pulsar("Cambiar el tamaño", en: ventanaApp?.attachedSheet) { m.hojaExportar?.campos.tamano = nil }
            _ = await esperar(tope: 3) { m.hojaExportar?.campos.tamano == nil }
            _ = pulsar("Cambiar el tamaño", en: ventanaApp?.attachedSheet) { m.hojaExportar?.campos.tamano = .init() }
            // Con el tamaño, cinco campos de texto: la medida, el nombre, «empezar en» y la subcarpeta (X8), y el de la receta.
            _ = await esperar(tope: 3) { m.hojaExportar?.campos.tamano != nil && self.camposHoja().count == 5 }
            var ladoAppKit = false
            // Con coma decimal, como se escribe en español.
            if camposHoja().count == 5, teclear(camposHoja()[0], "200,0") {
                ventanaApp?.attachedSheet?.makeFirstResponder(nil)
                ladoAppKit = await esperar(tope: 3) { m.hojaExportar?.campos.tamano?.valor == 200 } != nil
            }
            if !ladoAppKit { m.hojaExportar?.campos.tamano?.valor = 200 }
            exige(ladoAppKit && m.hojaExportar?.cambiada == true,
                  "el lado largo tecleado en la hoja: \(ladoAppKit) (\(camposHoja().count) campos, casilla por AppKit \(tamanoAppKit))")

            // Guardar como propia y renombrar, por el campo del nombre y sus botones.
            let propias0 = (try? lib?.recetasExportacion().map(\.nombre)) ?? nil
            var guardarAppKit = false, renombrarAppKit = false
            if let campoNombre = camposHoja().last, teclear(campoNombre, "Guion X6") {
                _ = await esperar(tope: 3) { m.hojaExportar?.nombre == "Guion X6" }
                guardarAppKit = pulsar("Guardar como propia", en: ventanaApp?.attachedSheet) { m.guardarRecetaExportacion() }
            }
            _ = await esperar(tope: 3) { m.hojaExportar?.receta.nombre == "Guion X6" }
            let guardada = (try? lib?.recetasExportacion().first { $0.nombre == "Guion X6" }) ?? nil
            let camposGuardados = guardada.flatMap { try? CamposExportacion(receta: $0) }
            exige(camposGuardados != nil && camposGuardados == m.hojaExportar?.campos && camposGuardados?.tamano?.valor == 200
                  && m.hojaExportar?.cambiada == false,
                  "guardar como propia: \(guardada?.parametros ?? "no está") frente a \(m.hojaExportar?.campos.parametros ?? "-")")
            if let campoNombre = camposHoja().last, teclear(campoNombre, "Guion X6 bis") {
                _ = await esperar(tope: 3) { m.hojaExportar?.nombre == "Guion X6 bis" }
                renombrarAppKit = pulsar("Renombrar", en: ventanaApp?.attachedSheet) { m.renombrarRecetaExportacion() }
            }
            _ = await esperar(tope: 3) { m.hojaExportar?.receta.nombre == "Guion X6 bis" }
            let nombres = (try? lib?.recetasExportacion().map(\.nombre)) ?? nil
            exige(nombres == (propias0 ?? []) + ["Guion X6 bis"], "renombrar: propias \(nombres ?? [])")
            // Un campo cambiado y sin guardar va a la exportación (y no a la receta): el lado largo a 150.
            let sinGuardar = camposHoja().count == 5 && teclear(camposHoja()[0], "150")
            _ = await esperar(tope: 3) { m.hojaExportar?.campos.tamano?.valor == 150 }
            exige(sinGuardar && m.hojaExportar?.cambiada == true, "el lado largo a 150 sin guardar: \(sinGuardar), \(String(describing: m.hojaExportar?.campos.tamano))")

            // Los blancos y negros en gris (T012), sin guardar: del negativo sale un canal, y de las otras dos, tres.
            let grisAppKit = pulsar("Los blancos y negros, en gris", en: ventanaApp?.attachedSheet) { m.hojaExportar?.campos.gris = true }
            exige(await esperar(tope: 3) { m.hojaExportar?.campos.gris == true } != nil, "la casilla del gris (por AppKit \(grisAppKit)) no llega a la receta")

            // Exportar las tres a una carpeta (el panel de carpetas de macOS no se conduce: se le da la carpeta al modelo).
            let carpeta = dir.appendingPathComponent("x6")
            try? FileManager.default.removeItem(at: carpeta)
            let te = Date()
            m.ultimoLote = nil
            await m.exportarDesdeHoja(a: carpeta)
            let inf = m.ultimoLote
            var leidos: [[String: Any]] = []
            for (k, e) in (inf?.entradas ?? []).enumerated() {
                guard case let .exportada(r) = e.resultado,
                      let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: r.path) as CFURL, nil),
                      let pr = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] else { continue }
                let w = pr[kCGImagePropertyPixelWidth] as? Int ?? 0, h = pr[kCGImagePropertyPixelHeight] as? Int ?? 0
                let exif = pr[kCGImagePropertyExifDictionary] != nil || pr[kCGImagePropertyTIFFDictionary] != nil
                let informados = Set(r.metadata ?? []).subtracting(["resolution"])
                let perfil = pr[kCGImagePropertyProfileName] as? String
                leidos.append(["nombre": (r.path as NSString).lastPathComponent, "tipo": CGImageSourceGetType(src) as String? ?? "-",
                               "lado": max(w, h), "metadatos": exif == !informados.isEmpty ? "como el informe" : "distintos del informe: \(informados.sorted()), EXIF \(exif)",
                               "perfil": perfil ?? "-", "modelo": pr[kCGImagePropertyColorModel] as? String ?? "-",
                               "original": (fotos3[k].nombre as NSString).deletingPathExtension])
            }
            let bien = leidos.count == 3 && leidos.allSatisfy {
                $0["tipo"] as? String == "public.jpeg" && $0["lado"] as? Int == 150 && $0["metadatos"] as? String == "como el informe"
                    && ($0["perfil"] as? String ?? "").contains("sRGB") && $0["modelo"] as? String == ($0["original"] as? String == "negativo_bn_16" ? "Gray" : "RGB")
                    && $0["nombre"] as? String == "\($0["original"] ?? "").jpg"
            }
            exige(bien && inf?.cancelado == false, "las tres exportadas, leídas del disco: \(leidos)")
            exige(fotos3.map { try? Data(contentsOf: URL(fileURLWithPath: $0.path)) } == huellas, "un original cambió al exportar")
            exige(m.exportacionRecordada?.receta == "Guion X6 bis" && m.exportacionRecordada?.carpeta == carpeta.path, "la hoja no recuerda receta y carpeta")
            await comoLaUltimaVez(m, carpeta: carpeta, exportados: inf, archivo: archivo)

            // Borrar la receta propia: se abre otra vez (vuelve a la última usada) y se borra por su botón.
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && self.activaEnMenus([archivo, "Exportar…"]) == true }
            _ = elegirEnMenus([archivo, "Exportar…"])
            _ = await esperar(tope: 5) { m.hojaExportar != nil && self.ventanaApp?.attachedSheet != nil }
            exige(m.hojaExportar?.receta.nombre == "Guion X6 bis" && m.hojaExportar?.campos.tamano?.valor == 200 && m.hojaExportar?.cambiada == false,
                  "la hoja no volvió a la última receta, tal como se guardó: \(m.hojaExportar?.receta.nombre ?? "-"), \(String(describing: m.hojaExportar?.campos.tamano))")
            try? await Task.sleep(for: .milliseconds(400))
            await capturar("24_hoja_exportar")
            let borrarAppKit = pulsar("Borrar la receta", en: ventanaApp?.attachedSheet) { m.borrarRecetaExportacion() }
            _ = await esperar(tope: 3) { m.hojaExportar?.receta.deFabrica == true }
            let trasBorrar = (try? lib?.recetasExportacion().map(\.nombre)) ?? nil
            exige(trasBorrar == propias0 && m.hojaExportar?.elegida == 0, "borrar: propias \(trasBorrar ?? [])")
            _ = pulsar("Cancelar", en: ventanaApp?.attachedSheet) { m.hojaExportar = nil }
            _ = await esperar(tope: 3) { m.hojaExportar == nil && self.ventanaApp?.attachedSheet == nil }

            // Los derechos de una receta propia, leídos del disco: la receta (creada en la biblioteca con sus derechos, que la
            // hoja no edita y pasa tal cual) se elige por el desplegable de la hoja y se exporta la activa.
            let conDerechos = try? lib?.crearRecetaExportacion("Guion X6 derechos", parametros:
                #"{"format":"jpeg","quality":80,"metadata":"copyright","rights":{"creator":"Guion X6","copyright":"© 2026 Guion X6"}}"#)
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && self.activaEnMenus([archivo, "Exportar…"]) == true }
            _ = elegirEnMenus([archivo, "Exportar…"])
            _ = await esperar(tope: 5) { m.hojaExportar != nil && recetaPop(m.hojaExportar?.receta.nombre ?? "-") != nil }
            let derechosPop = recetaPop(m.hojaExportar?.receta.nombre ?? "-").map { ElectorMenu($0, "Guion X6 derechos").abrirYElegir() } ?? false
            _ = await esperar(tope: 3) { m.hojaExportar?.receta.nombre == "Guion X6 derechos" }
            exige(derechosPop && m.hojaExportar?.campos.derechos.hay == true, "la receta con derechos por el desplegable: \(derechosPop), \(m.hojaExportar?.receta.nombre ?? "-")")

            // T019: con la hoja abierta, teclear en el nombre no dispara los atajos sin modificador del visor (`\`, `y`, `j`, ← y
            // →). Con eventos de teclado de verdad (`NSApp.sendEvent`), no insertando el texto; y el control, fuera de la hoja.
            let vistaMenu = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Dejar de comparar" || $0.title == "Antes y después, lado a lado" } == true }?.title ?? "-"
            let estadoVisor = { "\(m.comparar) \(m.verAntes) \(m.marcaRecorte) \(m.fotoSeleccionada?.id ?? -1)" }
            let visorAntes = estadoVisor()
            // Con la hoja delante, los atajos del visor salen desactivados en el menú (y su acción no hace nada).
            let menuDe = { (opcion: String) in NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == opcion } == true }?.title ?? "-" }
            let opcionesVisor = ["Ver el antes", "Antes y después, lado a lado", "Marcar el recorte", "Anterior", "Siguiente"]
            let activasConHoja = opcionesVisor.filter { activaEnMenus([menuDe($0), $0]) != false }
            var guardaCorrio = false
            m.atajoDelVisor { guardaCorrio = true }
            let atajosConHoja: Bool? = activasConHoja.isEmpty && !guardaCorrio ? false : true
            let teclas: [(String, UInt16)] = [("b", 11), ("l", 37), ("a", 0), ("n", 45), ("c", 8), ("o", 31), (" ", 49), ("y", 16),
                                               (" ", 49), ("n", 45), ("e", 14), ("g", 5), ("r", 15), ("o", 31), (" ", 49), ("j", 38),
                                               (" ", 49), ("\\", 42)]
            var tecleadoReal = "-"
            var trazaTeclas: [String] = []
            if let hoja = ventanaApp?.attachedSheet, let nombreCampo = camposHoja().last, teclear(nombreCampo, "") {
                for (c, k) in teclas { tecla(c, k, hoja) }
                try? await Task.sleep(for: .milliseconds(500))
                trazaTeclas.append("letras: \(estadoVisor())")
                tecla("\u{F702}", 123, hoja, [.numericPad, .function])
                tecla("\u{F703}", 124, hoja, [.numericPad, .function])
                trazaTeclas.append("← → al momento: \(estadoVisor())")
                try? await Task.sleep(for: .milliseconds(500))
                trazaTeclas.append("← → tras 0,5 s: \(estadoVisor()), cursor \(String(describing: (hoja.firstResponder as? NSTextView)?.selectedRange())))")
                tecleadoReal = m.hojaExportar?.nombre ?? "-"
            }
            exige(atajosConHoja == false && tecleadoReal == "blanco y negro j \\" && estadoVisor() == visorAntes,
                  "teclear en la hoja: activas con la hoja \(activasConHoja), la guarda dejó pasar \(guardaCorrio), en el campo «\(tecleadoReal)», visor \(visorAntes) → \(estadoVisor()), \(trazaTeclas)")
            m.hojaExportar?.nombre = ""

            m.hojaExportar?.soloLaActiva = true
            let activa = m.fotoSeleccionada
            let dirDerechos = dir.appendingPathComponent("x6_derechos")
            try? FileManager.default.removeItem(at: dirDerechos)
            var trazaVisor = [estadoVisor()]
            await m.exportarDesdeHoja(a: dirDerechos)
            trazaVisor.append(estadoVisor())
            let enDerechos = (try? FileManager.default.contentsOfDirectory(atPath: dirDerechos.path)) ?? []
            // ImageIO no sirve aquí: con XMP en el fichero, su diccionario TIFF no enseña Artist ni Software aunque estén en el
            // EXIF (medido el 18-dic); se leen las etiquetas del IFD0 directamente.
            let tiff = enDerechos.count == 1 ? textosIFD0((try? Data(contentsOf: dirDerechos.appendingPathComponent(enDerechos[0]))) ?? Data()) : [:]
            let esperadoDerechos = ((activa?.path).map { (($0 as NSString).lastPathComponent as NSString).deletingPathExtension + ".jpg" })
            exige(enDerechos == [esperadoDerechos ?? "-"] && tiff[0x13B] == "Guion X6" && tiff[0x8298] == "© 2026 Guion X6"
                  && tiff[0x131]?.hasPrefix("CedarLabs") == true && tiff[0x10F] == nil && tiff[0x110] == nil,
                  "los derechos de la receta, leídos del disco: \(enDerechos), \(tiff)")
            if m.aviso != nil { await cerrarAviso(m) }
            trazaVisor.append(estadoVisor())
            if let id = conDerechos?.id { try? lib?.borrarRecetaExportacion(id) }
            exige(((try? lib?.recetasExportacion().map(\.nombre)) ?? nil) == propias0, "la receta con derechos no se borró")

            // El control de T019: los mismos atajos, con el visor delante y sin hoja, sí cambian el visor (si no, la prueba de
            // arriba no prueba nada). Se deshacen con la misma tecla.
            let menuDeVuelta = await esperar(tope: 5) {
                self.ventanaApp?.attachedSheet == nil && !m.hojaDelante && self.activaEnMenus([vistaMenu, "Antes y después, lado a lado"]) == true
            } != nil
            trazaVisor.append("menú de vuelta \(menuDeVuelta), hoja delante \(m.hojaDelante)")
            var controlAtajos = false
            if let w = ventanaApp {
                trazaVisor.append(estadoVisor())
                w.makeKeyAndOrderFront(nil)
                _ = w.makeFirstResponder(nil)
                trazaVisor.append("\(estadoVisor()) fr \(String(describing: w.firstResponder.map { type(of: $0) }))")
                let antes = m.comparar
                tecla("y", 16, w)
                trazaVisor.append(estadoVisor())
                controlAtajos = m.comparar != antes
                if controlAtajos { tecla("y", 16, w) }
                trazaVisor.append(estadoVisor())
            }
            exige(controlAtajos && estadoVisor() == visorAntes,
                  "control de T019: «y» con el visor delante alternó la comparación \(controlAtajos); visor \(visorAntes) → \(estadoVisor()), pasos \(trazaVisor)")

            // Cancelar un lote desde la barra: seis exportaciones ampliadas a 4000 px (unos 0,3 s cada una), para que el botón
            // llegue con el lote en marcha.
            let grande = RecetaExportacion(nombre: "Guion X6 grande",
                                           parametros: #"{"format":"jpeg","quality":90,"resize":{"mode":"longEdge","value":4000},"dontEnlarge":false}"#)
            let cancelada = dir.appendingPathComponent("x6_cancelada")
            try? FileManager.default.removeItem(at: cancelada)
            m.ultimoLote = nil
            let tc = Date()
            let tarea = Task { await m.exportarLote(fotos3 + fotos3, receta: grande, a: cancelada) }
            _ = await esperar(tope: 5) { m.lote != nil }
            let cancelarAppKit = pulsar("Cancelar la exportación", en: ventanaApp) { m.cancelarLote() }
            await tarea.value
            let ic = m.ultimoLote
            var exportadas: Set<String> = [], canceladas = 0
            for e in ic?.entradas ?? [] {
                if case let .exportada(r) = e.resultado { exportadas.insert((r.path as NSString).lastPathComponent) }
                if case .cancelada = e.resultado { canceladas += 1 }
            }
            let enDisco = Set((try? FileManager.default.contentsOfDirectory(atPath: cancelada.path)) ?? [])
            let enteras = enDisco.allSatisfy { n in
                CGImageSourceCreateWithURL(cancelada.appendingPathComponent(n) as CFURL, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) } != nil
            }
            exige(ic?.cancelado == true && canceladas > 0 && ic?.entradas.count == 6 && enDisco == exportadas && enteras,
                  "cancelar desde la barra: botón \(cancelarAppKit), \(canceladas) canceladas, en disco \(enDisco.sorted()) frente a \(exportadas.sorted()), enteras \(enteras)")
            if m.aviso != nil { await cerrarAviso(m) }
            paso("hoja_exportar_x6", ["segundos": Date().timeIntervalSince(te), "leidos": leidos.count, "cancelar_segundos": Date().timeIntervalSince(tc),
                                      "cancelar_exportadas": exportadas.count, "cancelar_canceladas": canceladas, "lado_appkit": ladoAppKit, "tamano_por_appkit": tamanoAppKit,
                                      "guardar_por_appkit": guardarAppKit, "renombrar_por_appkit": renombrarAppKit, "borrar_por_appkit": borrarAppKit,
                                      "cancelar_por_appkit": cancelarAppKit, "desplegable": grandePop && vueltaPop && derechosPop,
                                      "t019_tecleado": tecleadoReal, "t019_control": controlAtajos,
                                      "t019_traza": (trazaTeclas + trazaVisor).joined(separator: " | ")])
        }
    }

    // I13.4, X8: el nombre, la subcarpeta y el destino, tecleados en la hoja. Una ficha que CedarLabs no puede llenar se
    // dice en la hoja y no deja exportar; con una plantilla de carrete y una subcarpeta, las tres fotos quedan en disco con
    // los nombres esperados (calculados aquí con lo que dice la biblioteca, no con el motor); y «junto al original», elegido
    // en la hoja, deja cada una al lado de su original sin tocarlo (la jpg, numerada: su original se llama igual).
    private func seccionX8(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            let tx8 = Date()
            m.espacio = .studio
            let rollo = try? lib?.crearCarrete(DatosCarrete(name: "Guion X8", emulsion: "HP5 Plus"))
            _ = try? lib?.colocar(foto: p3.id, carrete: rollo?.id, numero: 7)
            _ = try? lib?.colocar(foto: jpg.id, carrete: rollo?.id, numero: 12)
            m.recargarBiblioteca()
            await m.pulsar(p3.id, [])
            m.elegirTodas()
            let fotos3 = m.fotosElegidas
            let huellas = fotos3.map { try? Data(contentsOf: URL(fileURLWithPath: $0.path)) }
            let archivo = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Exportar…" } == true }?.title ?? "-"
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && self.activaEnMenus([archivo, "Exportar…"]) == true }
            _ = elegirEnMenus([archivo, "Exportar…"])
            _ = await esperar(tope: 5) { m.hojaExportar != nil && self.ventanaApp?.attachedSheet != nil }
            if m.hojaExportar?.elegida != 0 { m.elegirRecetaExportacion(0) }
            _ = await esperar(tope: 3) { self.camposHoja().count == 5 }
            let campo = { (prompt: String) in self.camposHoja().first { $0.placeholderString == prompt } }
            var tecleadas = 0
            if camposHoja().count == 5, teclear(camposHoja()[0], "300") { tecleadas += 1 }
            // Una ficha que no se puede llenar: el error en la hoja (el botón de exportar se desactiva con él; un botón de
            // SwiftUI no se lee desde AppKit, T025) y pedir exportar no hace nada: ni panel, ni lote, ni se cierra la hoja.
            if let c = campo("{name}"), teclear(c, "{rating}_{name}") { tecleadas += 1 }
            _ = await esperar(tope: 3) { m.hojaExportar?.errorDeCampos != nil }
            try? await Task.sleep(for: .milliseconds(300))
            let errorDicho = m.hojaExportar?.errorDeCampos ?? "-"
            m.ultimoLote = nil
            // Sin el error, pedir exportar abriría el panel de carpetas, que no se conduce: el paso ya está rojo y no se pide.
            if m.hojaExportar?.errorDeCampos != nil { m.elegirCarpetaYExportar() }
            try? await Task.sleep(for: .milliseconds(300))
            let desactivado = m.hojaExportar?.errorDeCampos != nil && m.hojaExportar != nil && m.lote == nil && m.ultimoLote == nil
            exige(errorDicho == "Nombre: «{rating}»: CedarLabs no guarda valoraciones, así que no puede llenarla" && desactivado,
                  "una ficha que no se puede llenar: \(errorDicho); exportar no hizo nada \(desactivado)")
            await capturar("25_hoja_exportar_x8_error")
            if let c = campo("{name}"), teclear(c, "{carrete}_{fotograma:2}_{name}") { tecleadas += 1 }
            if let c = campo("ninguna"), teclear(c, "{emulsion}/x8") { tecleadas += 1 }
            ventanaApp?.attachedSheet?.makeFirstResponder(nil)
            _ = await esperar(tope: 3) {
                m.hojaExportar?.campos.nombre == "{carrete}_{fotograma:2}_{name}" && m.hojaExportar?.campos.subcarpeta == "{emulsion}/x8"
                    && m.hojaExportar?.errorDeCampos == nil && m.hojaExportar?.campos.tamano?.valor == 300
            }
            exige(tecleadas == 4 && m.hojaExportar?.errorDeCampos == nil && m.hojaExportar?.campos.subcarpeta == "{emulsion}/x8",
                  "la plantilla tecleada: \(tecleadas) de 4, error \(m.hojaExportar?.errorDeCampos ?? "ninguno"), \(String(describing: m.hojaExportar?.campos))")
            await capturar("26_hoja_exportar_x8")

            // Lo esperado, con lo que dice la biblioteca: carrete, número a dos cifras y emulsión; sin carrete, las fichas vacías.
            let rollos = Dictionary(uniqueKeysWithValues: ((try? lib?.carretes()) ?? []).map { ($0.id, $0) })
            let enLib = Dictionary(uniqueKeysWithValues: ((try? lib?.fotos()) ?? []).map { ($0.id, $0) })
            let esperado = Set(fotos3.map { f -> String in
                let g = enLib[f.id], r = g?.roll_id.flatMap { rollos[$0] }
                let numero = g?.number.map { String(format: "%02d", $0) } ?? ""
                let nivel = (r?.emulsion ?? "").isEmpty ? [] : [r?.emulsion ?? ""]
                return (nivel + ["x8", "\(r?.name ?? "")_\(numero)_\((f.nombre as NSString).deletingPathExtension).jpg"]).joined(separator: "/")
            })
            let carpeta = dir.appendingPathComponent("x8")
            try? FileManager.default.removeItem(at: carpeta)
            m.ultimoLote = nil
            await m.exportarDesdeHoja(a: carpeta)
            let enDisco = Set((FileManager.default.enumerator(atPath: carpeta.path)?.allObjects as? [String] ?? [])
                .filter { $0.hasSuffix(".jpg") })
            exige(enDisco == esperado && esperado.contains("HP5 Plus/x8/Guion X8_07_p3_16.jpg"),
                  "los nombres en disco: \(enDisco.sorted()) frente a \(esperado.sorted())")

            // Junto al original, por el selector de la hoja y su botón.
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && self.activaEnMenus([archivo, "Exportar…"]) == true }
            _ = elegirEnMenus([archivo, "Exportar…"])
            _ = await esperar(tope: 5) { m.hojaExportar != nil && self.ventanaApp?.attachedSheet != nil }
            var juntoAppKit = false
            if let seg = controlesDe(ventanaApp?.attachedSheet).compactMap({ $0 as? NSSegmentedControl }).first(where: { s in
                (0..<s.segmentCount).contains { s.label(forSegment: $0) == "Junto al original" } }),
               let i = (0..<seg.segmentCount).first(where: { seg.label(forSegment: $0) == "Junto al original" }) {
                seg.selectedSegment = i
                juntoAppKit = seg.sendAction(seg.action, to: seg.target)
            }
            _ = await esperar(tope: 3) { m.hojaExportar?.campos.juntoAlOriginal == true }
            if m.hojaExportar?.campos.juntoAlOriginal != true { m.hojaExportar?.campos.juntoAlOriginal = true; juntoAppKit = false }
            m.ultimoLote = nil
            try? await Task.sleep(for: .milliseconds(300))
            let botonJunto = pulsar("Exportar junto a cada original", en: ventanaApp?.attachedSheet) { m.elegirCarpetaYExportar() }
            _ = await esperar(tope: 20) { m.ultimoLote != nil && m.lote == nil }
            let rutas = (m.ultimoLote?.entradas ?? []).map { e -> String in
                if case let .exportada(r) = e.resultado { return r.path } else { return "\(e.resultado)" }
            }
            let junto = fotos3.map { f -> String in
                let base = (f.path as NSString).deletingPathExtension
                return f.nombre.hasSuffix(".jpg") ? base + "-2.jpg" : base + ".jpg"
            }
            exige(juntoAppKit && rutas == junto && junto.allSatisfy { $0.hasPrefix(self.dir.path + "/") },
                  "junto al original: selector \(juntoAppKit), \(rutas) frente a \(junto) (en \(self.dir.path))")
            exige(fotos3.map { try? Data(contentsOf: URL(fileURLWithPath: $0.path)) } == huellas, "un original cambió al exportar junto a él")
            // Lo exportado junto a los originales se quita: los pasos siguientes ven la carpeta como estaba.
            for r in rutas where junto.contains(r) { try? FileManager.default.removeItem(atPath: r) }
            if m.aviso != nil { await cerrarAviso(m) }
            paso("hoja_exportar_x8", ["segundos": Date().timeIntervalSince(tx8), "tecleadas": tecleadas, "error_dicho": errorDicho,
                                      "exportar_no_hizo_nada": desactivado, "en_disco": enDisco.sorted(), "junto_por_appkit": juntoAppKit,
                                      "boton_junto_por_appkit": botonJunto])
        }
    }

    // I13.4, X7: las recetas de revelado, por la barra de menús. La p3 se guarda como receta con la luz, el color y la
    // conversión del negativo (el nombre, tecleado en la hoja); aplicarla a la jpg sola da lo mismo que pegarle la p3 con
    // esos grupos y se deshace en un paso; aplicarla a las tres elegidas deja la jpg y el negativo como pegarles a cada
    // una, la p3 igual, y se deshace en un paso; un nombre repetido se dice en la hoja; renombrar y borrar, por su hoja.
    // Al acabar, la biblioteca queda como estaba.
    private func seccionX7(_ m: Modelo, p3: Foto, jpg: Foto, neg: Foto, lib: BibliotecaMotor?) async {
        do {
            let tx = Date()
            m.espacio = .studio
            await m.pulsar(p3.id, [])
            let doc = { (id: Int64) in (try? lib?.documento(foto: id)) ?? nil }
            let antesP3 = doc(p3.id), antesJ = doc(jpg.id), antesN = doc(neg.id)
            let grupos = ["light", "color", "convertNegative"]
            var espJ: Documento?, espN: Documento?, sinConvJ = false, sinConvN = false
            if case let .proceso2(o)? = antesP3, case let .proceso2(dj)? = antesJ, case let .proceso2(dn)? = antesN,
               let rj = try? dj.pegando(o, grupos: grupos), let rn = try? dn.pegando(o, grupos: grupos) {
                (espJ, espN) = (.proceso2(rj.documento), .proceso2(rn.documento))
                (sinConvJ, sinConvN) = (rj.conversionSinPegar, rn.conversionSinPegar)
            }
            exige(espJ != nil && espN != nil && espJ != antesJ && espN != antesN,
                  "el diferencial de X7 no distinguiría nada (la jpg y el negativo, sin un 0.2 distinto de la p3)")
            let guardarTitulo = "Guardar los ajustes como receta…"
            let edicion = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == guardarTitulo } == true }?.title ?? "-"
            let recetas0 = ((try? lib?.recetasRevelado().map(\.nombre)) ?? nil) ?? []
            let abrirGuardar = { @MainActor () async -> Bool in
                _ = await self.esperar(tope: 3) { self.activaEnMenus([edicion, guardarTitulo]) == true }
                let pedido = self.elegirEnMenus([edicion, guardarTitulo])
                _ = await self.esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil }
                return pedido && m.guardandoReceta && self.ventanaApp?.attachedSheet != nil
            }
            let teclearNombre = { @MainActor (nombre: String, valor: @escaping @MainActor () -> String?) async -> Bool in
                guard let campo = self.camposHoja().first, self.teclear(campo, nombre) else { return false }
                return await self.esperar(tope: 3) { valor() == nombre } != nil
            }
            let abierta = await abrirGuardar()
            exige(abierta, "«\(edicion) ▸ \(guardarTitulo)» no abrió la hoja en modo receta")
            m.gruposElegidos = Set(grupos)
            let tecleado = await teclearNombre("Guion X7") { m.nombreReceta }
            if !tecleado { m.nombreReceta = "Guion X7" }
            await capturar("25_guardar_receta")
            let guardarAppKit = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarRecetaRevelado() }
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && m.recetasRevelado.contains { $0.nombre == "Guion X7" } }
            let receta = m.recetasRevelado.first { $0.nombre == "Guion X7" }
            let guardado = receta.flatMap { try? lib?.documentoDeReceta($0.id) }
            exige(receta?.grupos == grupos && guardado == antesP3 && !m.guardandoReceta,
                  "guardar la receta: \(receta.map { "\($0.nombre) \($0.grupos ?? [])" } ?? "no está"), revelado igual \(guardado == antesP3)")
            // Otra vez con el mismo nombre: el error se queda en la hoja y no se guarda nada.
            let otraVez = await abrirGuardar()
            m.gruposElegidos = ["light"]
            if !(await teclearNombre("Guion X7") { m.nombreReceta }) { m.nombreReceta = "Guion X7" }
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarRecetaRevelado() }
            _ = await esperar(tope: 3) { m.errorReceta != nil }
            let repetida = m.errorReceta ?? "-"
            exige(otraVez && repetida == "Ya hay una receta «Guion X7»" && ventanaApp?.attachedSheet != nil
                  && m.recetasRevelado.filter { $0.nombre == "Guion X7" }.count == 1,
                  "un nombre repetido: \(repetida), hoja \(ventanaApp?.attachedSheet != nil)")
            _ = pulsar("Cancelar", en: ventanaApp?.attachedSheet) { m.cerrarHojaGrupos() }
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && !m.eligiendoGrupos }

            // A la jpg sola, por «Aplicar una receta ▸ Guion X7»: como pegarle la p3 con esos grupos; un paso de deshacer.
            await m.pulsar(jpg.id, [])
            let titulo1 = m.tituloAplicarReceta
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, titulo1, "Guion X7"]) == true }
            let unaPorMenu = elegirEnMenus([edicion, titulo1, "Guion X7"])
            await finDeEvento("aplicar una receta a la activa")
            exige(unaPorMenu && titulo1 == "Aplicar una receta" && doc(jpg.id) == espJ && m.documento == espJ,
                  "«\(titulo1) ▸ Guion X7» a la jpg: \(unaPorMenu), no dejó lo mismo que pegarle la p3")
            exige(doc(p3.id) == antesP3 && doc(neg.id) == antesN, "aplicar a la activa tocó otras fotos")
            let dicho1 = m.aviso ?? ""
            exige(dicho1.contains("conversión del negativo") == sinConvJ, "el aviso de la conversión en la jpg: «\(dicho1)», esperado \(sinConvJ)")
            await cerrarAviso(m)
            let deshacer1 = m.undoManager?.undoActionName ?? "-"
            m.undoManager?.undo()
            exige(deshacer1 == "Receta: Guion X7" && doc(jpg.id) == antesJ && m.documento == antesJ,
                  "deshacer la receta en la jpg: «\(deshacer1)», vuelve \(doc(jpg.id) == antesJ)")
            await miniaturasAlDia("deshacer la receta en la activa", m)

            // A las tres elegidas, con la jpg activa (se relee): la jpg y el negativo como pegarles a cada una, la p3 (de la que
            // salió) igual; un paso de deshacer.
            await m.pulsar(jpg.id, [])
            m.elegirTodas()
            let titulo3 = m.tituloAplicarReceta
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, titulo3, "Guion X7"]) == true }
            m.ultimaSincronizacion = nil
            let tresPorMenu = elegirEnMenus([edicion, titulo3, "Guion X7"])
            _ = await esperar(tope: 5) { m.ultimaSincronizacion != nil }
            await finDeEvento("aplicar una receta a las elegidas")
            exige(tresPorMenu && titulo3 == "Aplicar una receta a las 3 elegidas" && doc(jpg.id) == espJ && doc(neg.id) == espN,
                  "«\(titulo3) ▸ Guion X7»: \(tresPorMenu), no dejó lo mismo que pegar a cada una")
            exige(doc(p3.id) == antesP3 && m.seleccion == jpg.id && m.documento == espJ
                  && Set(m.ultimaSincronizacion?.cambiadas ?? []) == [jpg.id, neg.id],
                  "la p3 cambió con su propia receta, la activa no se releyó (\(m.documento == espJ)), o cambiadas \(m.ultimaSincronizacion?.cambiadas ?? [])")
            await miniaturasAlDia("aplicar una receta a las elegidas", m)
            let dicho3 = m.aviso ?? ""
            exige(dicho3.contains("conversión del negativo no se pegó en \(neg.nombre)") == sinConvN,
                  "el aviso de la conversión en el negativo: «\(dicho3)», esperado \(sinConvN)")
            await cerrarAviso(m)
            let deshacer3 = m.undoManager?.undoActionName ?? "-"
            m.undoManager?.undo()
            exige(deshacer3 == "Receta: Guion X7" && doc(jpg.id) == antesJ && doc(neg.id) == antesN && doc(p3.id) == antesP3
                  && m.documento == antesJ, "deshacer la receta en las elegidas: «\(deshacer3)»")
            await miniaturasAlDia("deshacer la receta en las elegidas", m)
            if m.aviso != nil { await cerrarAviso(m) }

            // I13.4, X9 (DT043): las favoritas y la cantidad de una receta propia.
            let t9 = Date()
            // Marcar «Guion X7» como favorita por «Edición ▸ Recetas favoritas»: sale arriba de «Aplicar una receta» (y sigue en
            // su sitio), se guarda en la biblioteca y no cambia ninguna foto ni deja un paso de deshacer.
            let deshacerAntes = m.undoManager?.undoActionName
            await m.pulsar(jpg.id, [])
            let tituloR = m.tituloAplicarReceta
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, "Recetas favoritas", "Guion X7"]) == true }
            let marcadaPorMenu = elegirEnMenus([edicion, "Recetas favoritas", "Guion X7"])
            _ = await esperar(tope: 3) { m.recetasFavoritas.contains { $0.nombre == "Guion X7" } }
            // SwiftUI rehace los menús de la barra tras el cambio del modelo, no en el mismo ciclo (medido el 18-dic: leídos
            // al momento, salían los de antes).
            _ = await esperar(tope: 3) { self.titulosEnMenus([edicion, "Recetas favoritas"]).contains("✓Guion X7") }
            let enLib = ((try? lib?.recetasRevelado()) ?? nil)?.first { $0.nombre == "Guion X7" }?.favorita == true
            let marcas = titulosEnMenus([edicion, "Recetas favoritas"])
            let enAplicar = titulosEnMenus([edicion, tituloR])
            let arriba = enAplicar.filter { $0 == "Guion X7" }.count == 2
                && recetas0.allSatisfy { r in (enAplicar.firstIndex(of: r) ?? 0) > (enAplicar.firstIndex(of: "Guion X7") ?? .max) }
            exige(marcadaPorMenu && enLib && marcas.contains("✓Guion X7") && arriba,
                  "marcar «Guion X7» como favorita: por menú \(marcadaPorMenu), en la biblioteca \(enLib), marcas \(marcas), «\(tituloR)» \(enAplicar)")
            exige(doc(jpg.id) == antesJ && doc(p3.id) == antesP3 && m.undoManager?.undoActionName == deshacerAntes,
                  "marcar una favorita cambió una foto o dejó un paso de deshacer («\(m.undoManager?.undoActionName ?? "-")»)")
            _ = elegirEnMenus([edicion, "Recetas favoritas", "Guion X7"])
            _ = await esperar(tope: 3) { m.recetasFavoritas.isEmpty }
            _ = await esperar(tope: 3) { self.titulosEnMenus([edicion, tituloR]).filter { $0 == "Guion X7" }.count == 1 }
            let quitada = m.recetasFavoritas.isEmpty && titulosEnMenus([edicion, tituloR]).filter { $0 == "Guion X7" }.count == 1
                && ((try? lib?.recetasRevelado()) ?? nil)?.contains { $0.favorita } == false
            exige(quitada, "quitar la favorita: \(titulosEnMenus([edicion, tituloR]))")

            // Un preset de fábrica favorito, por el panel: «Aplicar un preset ▸ Marcar como favorito ▸ su grupo ▸ Color vivo»;
            // sale arriba del menú, y desde ahí se aplica. Los presets y la cantidad están en el Darkroom.
            m.espacio = .darkroom
            let popPresets = { self.controles().compactMap { $0 as? NSPopUpButton }.first { $0.title == "Aplicar un preset" } }
            let grupoVivo = Modelo.presets.flatMap { pr in pr.grupos.first { g in pr.de(g.id).contains { $0.id == "lc.vivid-pop" } } }?.nombre ?? "-"
            let presets0 = m.presetsFavoritos
            _ = await esperar(tope: 10) { popPresets() != nil }
            let marcarPreset = popPresets().map { ElectorMenu($0, ruta: ["Marcar como favorito", grupoVivo, "Color vivo"]).abrirYElegir() } ?? false
            _ = await esperar(tope: 3) { m.presetsFavoritos.contains("lc.vivid-pop") }
            let libPresets = ((try? lib?.presetsFavoritos()) ?? nil) ?? []
            exige(presets0.isEmpty && marcarPreset && m.presetsFavoritos == ["lc.vivid-pop"] && libPresets == ["lc.vivid-pop"],
                  "marcar «Color vivo» por el panel: \(marcarPreset) (grupo \(grupoVivo)), favoritos \(presets0) → \(m.presetsFavoritos), biblioteca \(libPresets)")
            let alAbrir = popPresets().map { ElectorMenu($0, "Color vivo") }
            let aplicadoArriba = alAbrir?.abrirYElegir() ?? false
            await finDeEvento("aplicar un preset favorito")
            let vistos = alAbrir?.vistas ?? []
            let primeroVivo = vistos.firstIndex(of: "Color vivo") ?? .max
            let primerGrupo = vistos.firstIndex(of: grupoVivo) ?? -1
            exige(aplicadoArriba && primeroVivo < primerGrupo && m.presetVigente?.id == "lc.vivid-pop" && m.valorDocumento("light.contrast") == 18,
                  "el favorito arriba del menú y aplicado desde ahí: \(aplicadoArriba), visto \(vistos.prefix(6))")
            m.undoManager?.undo()
            _ = popPresets().map { ElectorMenu($0, ruta: ["Marcar como favorito", grupoVivo, "Color vivo"]).abrirYElegir() }
            _ = await esperar(tope: 3) { m.presetsFavoritos.isEmpty }
            exige(m.presetsFavoritos.isEmpty && (((try? lib?.presetsFavoritos()) ?? nil) ?? ["?"]).isEmpty && doc(jpg.id) == antesJ,
                  "quitar el preset favorito: \(m.presetsFavoritos), o la jpg no volvió")

            // El preset de CedarLabs (T042), por su menú: «Aplicar un preset ▸ Laboratorio ▸ Noritsu». Deshacer vuelve.
            let nLab = deslizadores
            let porLab = popPresets().map { ElectorMenu($0, ruta: ["Laboratorio", "Noritsu"]).abrirYElegir() } ?? false
            await finDeEvento("aplicar «Noritsu» por su menú")
            // lo que deja su preset, y no un valor suyo escrito aquí: con T052 cambiaron
            let deNoritsu = try? m.presetVigente?.antes.conPreset("cl.noritsu", cantidad: 100)
            exige(porLab && m.presetVigente?.id == "cl.noritsu" && deNoritsu.map { m.documento == .proceso2($0) } == true,
                  "«Noritsu» por el menú: \(porLab), preset \(m.presetVigente?.id ?? "-"), saturación \(m.valorDocumento("color.saturation") ?? -1)")
            await capturar("x9_noritsu")
            m.undoManager?.undo()
            exige(await esperar(tope: 3) { doc(jpg.id) == antesJ } != nil, "deshacer «Noritsu» no deja la jpg como estaba")
            exige(await esperar { self.deslizadores == nLab } != nil, "tras deshacer «Noritsu», la cantidad sigue en la ventana (\(nLab) → \(deslizadores))")

            // La cantidad de «Guion X7» en la jpg sola: al 100 %, lo de X7; al 50 % y al 0 %, `pegando(…, cantidad:)` sobre la
            // jpg de antes; cada cambio, un paso de deshacer, y deshacer quita la cantidad.
            let n0 = deslizadores
            let porMenu9 = elegirEnMenus([edicion, tituloR, "Guion X7"])
            await finDeEvento("aplicar la receta para su cantidad")
            if m.aviso != nil { await cerrarAviso(m) }
            let ofrecida = m.presetVigente?.receta != nil && m.presetVigente?.nombre == "Guion X7" && m.presetVigente?.cantidad == 100
            let enVentana = await esperar { self.deslizadores == n0 + 1 } != nil
            exige(porMenu9 && ofrecida && enVentana && doc(jpg.id) == espJ,
                  "la cantidad de la receta: por menú \(porMenu9), ofrecida \(ofrecida), en la ventana \(enVentana) (\(n0) → \(deslizadores))")
            await capturar("27_cantidad_receta")
            var cantidadBien = ofrecida && enVentana
            if case let .proceso2(rj) = antesJ, let id = receta?.id, case let .proceso2(o)? = try? lib?.documentoDeReceta(id) {
                for v in [50.0, 0.0] {
                    let doc0 = m.documento
                    m.previsualizarCantidad(v)
                    m.confirmarCantidad(desde: doc0)
                    await finDeEvento("cantidad de la receta al \(v) %")
                    if m.aviso != nil { await cerrarAviso(m) }
                    let esperado = try? rj.pegando(o, grupos: grupos, cantidad: v).documento
                    let ok = esperado != nil && doc(jpg.id) == .proceso2(esperado!) && m.documento == .proceso2(esperado!) && m.presetVigente?.cantidad == v
                    exige(ok, "la receta al \(v) % no es `pegando(…, cantidad:)` sobre la jpg de antes")
                    cantidadBien = cantidadBien && ok
                }
                exige(m.undoManager?.undoActionName == "Cantidad: Guion X7", "el paso de deshacer: «\(m.undoManager?.undoActionName ?? "-")»")
                exige(doc(jpg.id) == antesJ, "al 0 % la receta no deja la jpg como estaba")
            } else { exige(false, "sin el revelado de la jpg o de la receta para comparar la cantidad") }
            m.undoManager?.undo()
            exige(m.presetVigente == nil, "tras deshacer, la cantidad de la receta se sigue ofreciendo")
            m.undoManager?.undo()
            m.undoManager?.undo()
            exige(doc(jpg.id) == antesJ && m.documento == antesJ, "tres deshacer no vuelven a la jpg de antes de la receta")
            await miniaturasAlDia("cantidad de la receta", m)
            m.espacio = .studio
            await m.pulsar(p3.id, [])
            paso("favoritas_cantidad_x9", ["segundos": Date().timeIntervalSince(t9), "receta_por_menu": marcadaPorMenu,
                                           "preset_por_panel": marcarPreset, "aplicado_desde_favoritos": aplicadoArriba,
                                           "cantidad": cantidadBien])

            // Renombrar y borrar, por «Recetas de revelado…».
            _ = await esperar(tope: 3) { self.activaEnMenus([edicion, "Recetas de revelado…"]) == true }
            let hojaPorMenu = elegirEnMenus([edicion, "Recetas de revelado…"])
            _ = await esperar(tope: 5) { m.hojaRecetas != nil && self.ventanaApp?.attachedSheet != nil }
            if let id = receta?.id, m.hojaRecetas?.elegida != id {
                let pop = controlesDe(ventanaApp?.attachedSheet).compactMap { $0 as? NSPopUpButton }.first
                if !(pop.map { ElectorMenu($0, "Guion X7").abrirYElegir() } ?? false) { m.elegirRecetaRevelado(id) }
                _ = await esperar(tope: 3) { m.hojaRecetas?.elegida == id }
            }
            exige(hojaPorMenu && m.hojaRecetas?.elegida == receta?.id && m.hojaDelante,
                  "«\(edicion) ▸ Recetas de revelado…»: \(hojaPorMenu), elegida \(m.hojaRecetas?.elegida ?? -1)")
            await capturar("26_recetas_revelado")
            if !(await teclearNombre("Guion X7 bis") { m.hojaRecetas?.nombre }) { m.hojaRecetas?.nombre = "Guion X7 bis" }
            let renombrarAppKit = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarHojaReceta() }
            _ = await esperar(tope: 3) { m.recetasRevelado.contains { $0.nombre == "Guion X7 bis" } }
            let tras = ((try? lib?.recetasRevelado()) ?? nil) ?? []
            exige(tras.map(\.nombre).sorted() == (recetas0 + ["Guion X7 bis"]).sorted() && tras.first { $0.nombre == "Guion X7 bis" }?.id == receta?.id
                  && tras.first { $0.nombre == "Guion X7 bis" }?.grupos == grupos,
                  "renombrar: \(tras.map(\.nombre))")
            let borrarAppKit = pulsar("Borrar", en: ventanaApp?.attachedSheet) { m.borrarRecetaRevelado() }
            _ = await esperar(tope: 3) { !m.recetasRevelado.contains { $0.id == receta?.id } }
            let alFinal = ((try? lib?.recetasRevelado().map(\.nombre)) ?? nil) ?? []
            exige(alFinal == recetas0 && doc(jpg.id) == antesJ && doc(neg.id) == antesN && doc(p3.id) == antesP3,
                  "borrar la receta: \(alFinal), o cambió alguna foto")
            _ = pulsar("Cerrar", en: ventanaApp?.attachedSheet) { m.hojaRecetas = nil }
            _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && m.hojaRecetas == nil }
            if m.aviso != nil { await cerrarAviso(m) }
            paso("recetas_revelado_x7", ["segundos": Date().timeIntervalSince(tx), "nombre_tecleado": tecleado,
                                         "guardar_por_appkit": guardarAppKit, "renombrar_por_appkit": renombrarAppKit,
                                         "borrar_por_appkit": borrarAppKit, "repetida": repetida,
                                         "conversion_jpg": sinConvJ, "conversion_negativo": sinConvN])
        }
    }


    /// Las etiquetas de texto (ASCII) del IFD0 del EXIF de un JPEG, por número: Make 0x10F, Model 0x110, Software 0x131,
    /// Artist 0x13B, Copyright 0x8298. Un lector propio y mínimo porque ImageIO mezcla el XMP y esconde algunas.
    private func textosIFD0(_ d: Data) -> [Int: String] {
        let b = [UInt8](d)
        guard let i = (0..<max(0, b.count - 6)).first(where: { b[$0..<$0 + 6].elementsEqual([0x45, 0x78, 0x69, 0x66, 0, 0]) }) else { return [:] }
        let t = i + 6, le = b.count > t + 1 && b[t] == 0x49
        func u(_ o: Int, _ n: Int) -> Int {
            guard o >= 0, o + n <= b.count else { return -1 }
            return (0..<n).reduce(0) { $0 | Int(b[o + (le ? $1 : n - 1 - $1)]) << (8 * $1) }
        }
        let ifd = t + u(t + 4, 4), n = u(ifd, 2)
        var r: [Int: String] = [:]
        for k in 0..<max(0, n) {
            let e = ifd + 2 + 12 * k, tipo = u(e + 2, 2), cuenta = u(e + 4, 4)
            guard tipo == 2, cuenta > 0 else { continue }
            let o = cuenta <= 4 ? e + 8 : t + u(e + 8, 4)
            guard o >= 0, o + cuenta <= b.count else { continue }
            r[u(e, 2)] = String(decoding: b[o..<o + cuenta].prefix { $0 != 0 }, as: UTF8.self)
        }
        return r
    }

    /// Una tecla de verdad, bajada y subida, por `NSApp.sendEvent`: pasa por los atajos del menú y por el campo que tenga el
    /// foco, como una pulsación (T019). `teclear` no sirve para esto: inserta el texto sin eventos.
    func tecla(_ c: String, _ codigo: UInt16, _ w: NSWindow, _ flags: NSEvent.ModifierFlags = []) {
        // Con mayúsculas, la letra suelta va en minúscula: con «T» y «T», AppKit no reconoce ⇧T en un suceso fabricado; en el que manda
        // el teclado, sí (24-dic, medido con uno hecho por el sistema).
        for tipo in [NSEvent.EventType.keyDown, .keyUp] {
            if let e = NSEvent.keyEvent(with: tipo, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                                        windowNumber: w.windowNumber, context: nil, characters: c, charactersIgnoringModifiers: c.lowercased(),
                                        isARepeat: false, keyCode: codigo) { NSApp.sendEvent(e) }
        }
    }

    func bytes(_ i: CGImage?) -> Data? { i?.dataProvider?.data as Data? }

    /// De qué revelado de la foto es una miniatura que no es la suya: el paso de su historial que la da, para no buscarlo a ciegas.
    private func deQuienEs(_ img: CGImage?, _ f: Foto, _ lib: BibliotecaMotor, _ s: SesionMotor) -> String {
        guard let img else { return "ninguna" }
        for v in (try? lib.versiones(foto: f.id)) ?? [] {
            for p in ((try? lib.historial(version: v.id)) ?? []).reversed() {
                if let d = try? lib.documentoDelPaso(version: v.id, p.seq), let r = try? s.revelar(d, ladoMayor: 320), (diferenciaMaxima(img, r) ?? 255) <= 1 {
                    return "la del paso \(p.seq) («\(p.name)»\(p.current ? ", el puesto" : "")) de «\(v.name)»"
                }
            }
        }
        if let i = try? lib.documentoInicial(foto: f.id), let r = try? s.revelar(Documento.proceso2(i), ladoMayor: 320), (diferenciaMaxima(img, r) ?? 255) <= 1 { return "la de la foto sin tocar" }
        return "de \(img.width) × \(img.height), que no da ningún paso suyo"
    }

    /// E6: la miniatura de cada foto es el revelado de su documento guardado, a ≤ 1 nivel de 8 bits. La referencia se revela
    /// aparte, con una sesión nueva y el documento leído de la biblioteca (no del modelo); la miniatura se rehace en segundo
    /// plano, así que se le da tiempo. Una foto sin miniatura (Studio y la tira no se han enseñado) no cuenta.
    @discardableResult
    func miniaturasAlDia(_ momento: String, _ m: Modelo, tope: Double = 5, solo: Set<Int64>? = nil, exigir: Bool = true) async -> Int {
        guard let lib = try? BibliotecaMotor(ruta: biblioteca) else { exige(false, "E6, «\(momento)»: sin biblioteca"); return 1 }
        var malas: [String] = [], comparadas = 0
        for f in m.fotos where solo?.contains(f.id) ?? true {
            guard m.miniaturas[f.id] != nil else { continue }
            let guardado: Documento?? = try? lib.documento(foto: f.id)
            let doc: Documento? = (guardado ?? nil) ?? (try? lib.documentoInicial(foto: f.id)).map { .proceso2($0) }
            guard let doc, let s = try? SesionMotor(ruta: f.path), let ref = try? s.revelar(doc, ladoMayor: 320) else {
                malas.append("\(f.nombre): no se pudo revelar la referencia")
                continue
            }
            comparadas += 1
            var dif: Int?
            _ = await esperar(tope: miniaturasFalladas ? 0.2 : tope) { dif = self.diferenciaMaxima(m.miniaturas[f.id], ref); return (dif ?? 255) <= 1 }
            if (dif ?? 255) > 1 { malas.append("\(f.nombre): \(dif.map { "\($0) niveles" } ?? "otro tamaño"), y es \(self.deQuienEs(m.miniaturas[f.id], f, lib, s))") }
        }
        if exigir {
            if !malas.isEmpty { miniaturasFalladas = true }
            miniaturasComparadas[momento] = comparadas
            exige(malas.isEmpty, "E6, tras «\(momento)», miniaturas que no son el revelado de su documento guardado: \(malas.joined(separator: "; "))")
        }
        return malas.count
    }

    /// La mayor diferencia, en niveles de 8 bits, entre dos imágenes del mismo tamaño pintadas en el espacio de la segunda.
    private func diferenciaMaxima(_ a: CGImage?, _ b: CGImage) -> Int? {
        guard let a, a.width == b.width, a.height == b.height else { return nil }
        let espacio = b.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB)!
        func rgba(_ i: CGImage) -> [UInt8]? {
            var px = [UInt8](repeating: 0, count: i.width * i.height * 4)
            let ok = px.withUnsafeMutableBytes { p -> Bool in
                guard let c = CGContext(data: p.baseAddress, width: i.width, height: i.height, bitsPerComponent: 8, bytesPerRow: i.width * 4,
                                        space: espacio, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
                c.draw(i, in: CGRect(x: 0, y: 0, width: i.width, height: i.height))
                return true
            }
            return ok ? px : nil
        }
        guard let x = rgba(a), let y = rgba(b) else { return nil }
        var maximo = 0
        for k in stride(from: 0, to: x.count, by: 4) {
            maximo = max(maximo, abs(Int(x[k]) - Int(y[k])), abs(Int(x[k + 1]) - Int(y[k + 1])), abs(Int(x[k + 2]) - Int(y[k + 2])))
        }
        return maximo
    }

    private func aspectoEnBiblioteca(_ lib: BibliotecaMotor?, _ foto: Int64) -> Aspecto? {
        guard case let .proceso2(d)?? = try? lib?.documento(foto: foto) else { return nil }
        return try? d.aspecto()
    }

    private func valorEnBiblioteca(_ lib: BibliotecaMotor?, _ foto: Int64, _ control: String) -> Double? {
        guard case let .proceso2(d)?? = try? lib?.documento(foto: foto) else { return nil }
        return try? d.valor(control)
    }

    private func terminar(_ t0: Date) {
        // El guion acaba con `exit`, sin pasar por `applicationWillTerminate`: la GPU se cierra aquí (Lightcraft #620).
        exige(cerrarGPU(), "al acabar, el cierre de la GPU venció con trabajo dentro del driver")
        let informe: [String: Any] = ["motor": versionMotor, "segundos": Date().timeIntervalSince(t0), "menus_reabiertos": ElectorMenu.reabiertos, "pasos": pasos,
                                      "fallos": fallos, "ok": fallos.isEmpty]
        if let j = try? JSONSerialization.data(withJSONObject: informe, options: [.prettyPrinted, .sortedKeys]) {
            try? j.write(to: dir.appendingPathComponent("informe.json"))
        }
        print(fallos.isEmpty ? "guion: ok" : "guion: FALLA \(fallos)")
        let codigo: Int32 = fallos.isEmpty ? 0 : 1
        guard pausa else { exit(codigo) }
        // Suelta lo que retiene el guion para que `leaks` no lo cuente como vivo ni como perdido por error.
        modelo = nil
        FileManager.default.createFile(atPath: dir.appendingPathComponent("en_pausa").path, contents: nil)
        let seguir = dir.appendingPathComponent("seguir").path
        Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { _ in
            if FileManager.default.fileExists(atPath: seguir) { exit(codigo) }
        }
    }
}

/// Elige una opción de un menú desplegable de SwiftUI como lo haría el ratón (I13.2, D7): lo abre de verdad (`performClick`,
/// que no vuelve hasta que se cierra) y, ya abierto y relleno, activa la opción y lo cierra. Lo programado en los modos
/// comunes del bucle corre también mientras el menú sigue al ratón.
/// Con una ruta de títulos, baja por sus submenús ya abierto el desplegable (I13.4, X9), y `vistas` son los títulos del
/// primer nivel.
@MainActor
final class ElectorMenu: NSObject {
    let pop: NSPopUpButton
    let ruta: [String]
    private(set) var elegida = false
    /// Si el guion llegó a mirar el menú abierto en este intento.
    private var miro = false
    private(set) var vistas: [String] = []
    /// Qué pasó, para el fallo: cuánto duró abierto el menú, si llegó a mirarse y qué había.
    private(set) var traza = ""

    init(_ pop: NSPopUpButton, _ titulo: String) {
        self.pop = pop
        self.ruta = [titulo]
    }

    init(_ pop: NSPopUpButton, ruta: [String]) {
        self.pop = pop
        self.ruta = ruta
    }

    @objc private func elegir() {
        miro = true
        guard let raiz = pop.menu else { return }
        defer { raiz.cancelTracking() }
        vistas = raiz.items.map(\.title)
        var menu = raiz
        for (k, titulo) in ruta.enumerated() {
            if k > 0 {
                menu.delegate?.menuNeedsUpdate?(menu)
                menu.update()
            }
            guard let i = menu.items.firstIndex(where: { $0.title == titulo }) else { return }
            if k == ruta.count - 1 {
                guard menu.items[i].isEnabled else { return }
                menu.performActionForItem(at: i)
                elegida = true
                return
            }
            guard let s = menu.items[i].submenu else { return }
            menu = s
        }
    }

    /// Cuántos menús se cerraron desde fuera y se reabrieron, en toda la pasada (va al informe).
    private(set) static var reabiertos = 0

    /// Hace cuántos segundos tocó alguien el Mac (ratón, teclado o gesto), en cualquier app.
    private static var desdeElUltimoToque: Double {
        CGEventType(rawValue: ~0).map { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: $0) } ?? .infinity
    }

    /// Abre el menú y elige a los 0,3 s, con él abierto. El guion corre detrás de lo que haga quien use el Mac, y entonces macOS cierra
    /// a veces el menú de una app en segundo plano antes de que dé tiempo (22-dic: 3 de 39 con alguien usándolo; 0 de 80 sin
    /// nadie, con y sin una edición antes). Sólo en ese caso —cerrado sin que el guion lo tocara y con alguien activo en los
    /// últimos 5 s— se reabre, dos veces como mucho, y se cuenta. Con el Mac quieto, un menú que se cierra solo es un fallo.
    func abrirYElegir() -> Bool {
        for intento in 0..<3 {
            miro = false
            perform(#selector(elegir), with: nil, afterDelay: 0.3, inModes: [.common])
            let t0 = ProcessInfo.processInfo.systemUptime
            pop.performClick(nil)
            // Sin esto, el elegir pendiente saltaría después, con el menú ya cerrado.
            NSObject.cancelPreviousPerformRequests(withTarget: self)
            let toque = Self.desdeElUltimoToque
            traza = "menú \(ruta) abierto \(Int((ProcessInfo.processInfo.systemUptime - t0) * 1000)) ms (intento \(intento + 1)), elegida \(elegida), opciones \(vistas), "
                + "botón activo \(pop.isEnabled), en ventana \(pop.window != nil), app activa \(NSApp.isActive), alguien tocó el Mac hace \(toque < 1e6 ? "\(Int(toque * 1000)) ms" : "mucho")"
            if elegida { return true }
            Guion.traza(traza)
            guard !miro, toque < 5 else { return false }
            Self.reabiertos += 1
        }
        return false
    }
}
