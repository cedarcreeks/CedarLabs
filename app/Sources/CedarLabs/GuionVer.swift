import AppKit
import CedarKit

/// Moverse y ver (T088), por la app: ⌘+ y ⌘−, ↑ y ↓ en Studio, el Finder, los datos sobre la foto, el antes encima del después y sólo la
/// foto. Se mira dónde queda cada cosa en la ventana, no lo que dice el modelo.
extension Guion {
    /// Lo que se ve en el lienzo: el color de unos puntos suyos, de 0 a 1 desde arriba a la izquierda.
    private func puntosDelLienzo(_ ps: [CGPoint]) -> [[CGFloat]] {
        guard let l = lienzo(), let v = ventanaApp?.contentView, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return [] }
        v.cacheDisplay(in: v.bounds, to: rep)
        let e = CGFloat(rep.pixelsWide) / max(v.bounds.width, 1)
        return ps.map { p in
            let q = l.convert(CGPoint(x: p.x * l.bounds.width, y: p.y * l.bounds.height), to: nil)
            let c = rep.colorAt(x: Int(q.x * e), y: Int((v.bounds.height - q.y) * e))
            return c.map { [$0.redComponent, $0.greenComponent, $0.blueComponent] } ?? []
        }
    }

    /// Lo que haga `cuerpo`, con copias suyas de unos originales, ya importadas. Al acabar, la biblioteca del ensayo queda con las fotos que
    /// tenía y la de antes delante: lo que viene después las encontraría cambiadas, o de más (24-dic: 23 de más en la hoja de recetas).
    func conCopias(_ m: Modelo, _ copias: [(nombre: String, de: String)], _ cuerpo: ([URL]) async -> Void) async {
        guard let origen = ficheros.first?.deletingLastPathComponent(), let b = m.biblioteca else { return exige(false, "copias: sin originales o sin biblioteca") }
        let habia = Set(m.fotos.map(\.id)), activa = m.seleccion, espacio = m.espacio, carpeta = dir.appendingPathComponent("copias")
        var urls: [URL] = []
        do {
            try FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
            for c in copias {
                let u = carpeta.appendingPathComponent(c.nombre)
                try? FileManager.default.removeItem(at: u)
                try FileManager.default.copyItem(at: origen.appendingPathComponent(c.de), to: u)
                urls.append(u)
            }
        } catch { return exige(false, "copias: \(error)") }
        // Lo que había: las versiones de cada foto, cuál es la actual y el revelado de cada una.
        var habiaVersiones: [Int64: [(v: VersionFoto, doc: Documento)]] = [:]
        do {
            for id in habia { habiaVersiones[id] = try b.versiones(foto: id).map { ($0, try b.documento(version: $0.id)) } }
        } catch { return exige(false, "copias: no se leen los revelados: \(error)") }
        // Y se empieza sin nada elegido a medias: una sección de antes puede dejar varias fotos, un filtro o unos grupos marcados.
        let grupos = m.gruposElegidos
        m.gruposElegidos = Set(Modelo.grupos.filter(\.porDefecto).map(\.id))
        m.quitarFiltro()
        if let a = activa { await m.pulsar(a, []) }
        defer { m.gruposElegidos = grupos }
        if !urls.isEmpty { await m.importar(urls) }
        await cuerpo(urls)
        m.espacio = espacio
        if let a = activa, a != m.seleccion || m.elegidas.count > 1 {
            await m.pulsar(a, [])
            _ = await esperar(tope: 10) { m.seleccion == a && m.editada != nil }
        }
        m.quitarFiltro()
        var tocadas: [Int64] = []
        do {
            try b.quitar(fotos: b.fotos().map(\.id).filter { !habia.contains($0) })
            for (id, antes) in habiaVersiones {
                let ahora = try b.versiones(foto: id)
                var tocada = false
                for x in antes where try b.documento(version: x.v.id) != x.doc {
                    _ = try b.elegirVersion(x.v.id)
                    try b.guardar(x.doc, foto: id)
                    tocada = true
                }
                if let actual = antes.first(where: \.v.current), try b.versiones(foto: id).first(where: \.current)?.id != actual.v.id {
                    _ = try b.elegirVersion(actual.v.id)
                    tocada = true
                }
                for v in ahora where !antes.contains(where: { $0.v.id == v.id }) { try b.borrarVersion(v.id) }
                if tocada { tocadas.append(id) }
            }
        } catch { exige(false, "copias: no se deja como estaba: \(error)") }
        // Un paso de deshacer que quedara volvería a poner lo de esta sección en medio de otra.
        m.undoManager?.removeAllActions()
        m.recargarBiblioteca()
        m.releerDocumento()
        m.rehacerMiniaturas(tocadas)
        exige(Set(m.fotos.map(\.id)) == habia, "copias: quedan \(m.fotos.count) fotos y había \(habia.count)")
        let otras = habiaVersiones.filter { id, antes in
            (try? b.versiones(foto: id).map(\.id)) != antes.map(\.v.id) || antes.contains { (try? b.documento(version: $0.v.id)) != $0.doc }
        }
        exige(otras.isEmpty, "copias: \(otras.count) fotos no quedan con sus revelados")
    }

    /// Lo que una sección no puede dejar a la siguiente: fotos suyas, un original que ya no está, o una miniatura que no es la de su
    /// revelado. Sin mirarlo aquí sale más tarde, y parece de otra (24-dic: la receta «X7» fallaba por lo que dejaban las de antes).
    func comoEstaba(_ seccion: String, _ m: Modelo, habia: Set<Int64>) async {
        let nombres = { (ids: Set<Int64>) in m.fotos.filter { ids.contains($0.id) }.map(\.nombre).sorted().joined(separator: ", ") }
        let ahora = Set(m.fotos.map(\.id))
        exige(ahora.isSubset(of: habia), "«\(seccion)» deja fotos suyas: \(nombres(ahora.subtracting(habia)))")
        exige(habia.isSubset(of: ahora), "«\(seccion)» se lleva \(habia.subtracting(ahora).count) fotos")
        let sin = Set(m.fotos.filter { !FileManager.default.fileExists(atPath: $0.path) }.map(\.id))
        exige(sin.isEmpty, "«\(seccion)» deja fotos sin su original: \(nombres(sin))")
        await miniaturasAlDia("la sección \(seccion)", m, tope: 3)
    }

    func verT088(_ m: Modelo) async {
        guard let w = ventanaApp, let b = m.biblioteca else { return exige(false, "ver: sin ventana o sin biblioteca") }
        await conCopias(m, [("ver_grande.tif", "grande/banco_12mp.tif"), ("ver_datos.jpg", "meta_camara.jpg"), ("ver_otra.tif", "p3_16.tif")]) { u in
            await verZoom(m, u[0], w)
            await verDatosYApilado(m, u[1], w)
            await verSoloFoto(m, w)
            await verRejilla(m, b, w)
        }
    }

    private func abre(_ m: Modelo, _ url: URL) async -> Foto? {
        guard let f = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else { return nil }
        if m.seleccion != f.id { await m.seleccionar(f.id) }
        m.espacio = .darkroom
        if m.revelado == nil { m.pasarARevelado02() }
        m.zoom(.ajustar)
        guard await esperar(tope: 15, { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento && (self.lienzo()?.bounds.width ?? 0) > 1 }) != nil else { return nil }
        try? await Task.sleep(for: .milliseconds(200))
        ventanaApp?.makeFirstResponder(nil)
        return f
    }

    // MARK: V3

    private func verZoom(_ m: Modelo, _ url: URL, _ w: NSWindow) async {
        guard let f = await abre(m, url), let s = lienzo()?.enclosingScrollView as? ScrollVisor, let entera = s.aumentoAjustado else { return exige(false, "ver: no se abre la foto grande") }
        exige(abs(s.magnification / entera - 1) < 0.01, "zoom: no empieza entera")
        /// Una tecla, y el aumento al que lleva: el del visor y el del modelo.
        func pulsa(_ t: String, _ k: UInt16, _ flags: NSEvent.ModifierFlags = .command, a debe: CGFloat, _ que: String) async {
            tecla(t, k, w, flags)
            let llego = await esperar(tope: 3) { abs(s.magnification / debe - 1) < 1e-4 && abs(m.aumento / debe - 1) < 1e-4 } != nil
            exige(llego, "zoom, \(que): se queda en \(s.magnification) (el modelo, \(m.aumento)) y va a \(debe)")
        }
        let arriba = PasosZoom.escalones.filter { $0 > Double(entera) * 1.001 }.map { CGFloat($0) }
        // La primera, con ⌘= (el teclado de EE. UU.); el resto, con ⌘+.
        for (i, a) in arriba.enumerated() { await pulsa(i == 0 ? "=" : "+", i == 0 ? 24 : 30, a: a, "acercar a \(a)") }
        await pulsa("+", 30, a: 16, "acercar en el último")
        // Lejos del centro, el sitio que se mira se queda donde estaba.
        guard let l = lienzo() else { return }
        for a in [CGFloat(4), 2, 1] {
            let alto = s.documentVisibleRect.size
            s.contentView.scroll(to: CGPoint(x: l.bounds.width * 0.3 - alto.width / 2, y: l.bounds.height * 0.7 - alto.height / 2))
            s.reflectScrolledClipView(s.contentView)
            let de = CGPoint(x: s.documentVisibleRect.midX, y: s.documentVisibleRect.midY), tenia = s.magnification
            await pulsa("-", 27, a: tenia / 2, "alejar desde \(tenia)")
            let va = CGPoint(x: s.documentVisibleRect.midX, y: s.documentVisibleRect.midY)
            exige(max(abs(va.x - de.x), abs(va.y - de.y)) * s.magnification * (w.backingScaleFactor) <= 1.01, "zoom a \(a): el centro va de \(de) a \(va)")
        }
        while s.magnification > 0.26 { await pulsa("-", 27, a: s.magnification / 2, "alejar") }
        // Debajo del último escalón, la foto entera, si es alejar; y ahí se queda.
        let fin = min(entera, 0.25)
        await pulsa("-", 27, a: fin, "por debajo del 25 %")
        await pulsa("-", 27, a: fin, "otra vez")
        // Las dos que se comparan, a la vez y una sola vez.
        if let otra = m.fotos.first(where: { $0.id != f.id && $0.nombre == "ver_otra.tif" }) {
            await m.pulsar(f.id, [])
            await m.pulsar(otra.id, .command)
            await m.seleccionar(f.id)
            _ = await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil }
            tecla("c", 8, w)
            // La fija es la que estaba, y la otra pasa a ser la activa: hasta que no se abre, el zoom sería el de la de antes.
            if await esperar(tope: 10, {
                m.fija != nil && m.seleccion == otra.id && m.editada != nil && m.documentoVisto == m.documento && m.acople.fijo != nil && m.acople.activo != nil
            }) != nil {
                m.zoom(.cien)
                exige(await esperar(tope: 3) { m.acople.activo?.magnification == 1 && m.acople.fijo?.magnification == 1 } != nil, "zoom, comparando: no van las dos al 100 %")
                tecla("+", 30, w, .command)
                exige(await esperar(tope: 3) { m.acople.activo?.magnification == 2 && m.acople.fijo?.magnification == 2 } != nil,
                      "zoom, comparando: \(m.acople.activo?.magnification ?? 0) y \(m.acople.fijo?.magnification ?? 0), y van las dos al 200 %")
                try? await Task.sleep(for: .milliseconds(200))
                exige(m.acople.activo?.magnification == 2, "zoom, comparando: sigue acercando")
            } else { exige(false, "zoom: no se pudo comparar") }
            tecla("\u{1B}", 53, w)
            _ = await esperar(tope: 5) { m.fija == nil }
            await finDeEvento("T088, comparando")
        }
        m.zoom(.ajustar)
        paso("ver_zoom_t088", ["entera": Double(entera)])
    }

    // MARK: V6 y V7

    private func verDatosYApilado(_ m: Modelo, _ url: URL, _ w: NSWindow) async {
        guard await abre(m, url) != nil, let toma = m.toma else { return exige(false, "ver: no se abre la foto con datos") }
        let documento = m.documento
        func filas(_ n: String) -> String? { toma.filas.first { $0.nombre == n }?.valor }
        func pantalla() -> String { leido(w.contentView).map(\.texto).joined(separator: " ").folding(options: .diacriticInsensitive, locale: nil) }
        exige(m.lineasDatos.isEmpty, "datos: ya los hay")
        tecla("i", 34, w, .command)
        exige(await esperar(tope: 3) { m.datosEnFoto == 1 } != nil, "datos: ⌘I no los pone")
        exige(m.lineasDatos.first == url.lastPathComponent && m.lineasDatos.contains(filas("Fecha") ?? "?") && m.lineasDatos.contains { $0.contains(" × ") }, "datos, el fichero: \(m.lineasDatos)")
        try? await Task.sleep(for: .milliseconds(300))
        // Bajo el nombre (que está también en la barra), la fecha: ésa sólo sale aquí.
        let dia = (filas("Fecha") ?? "?").components(separatedBy: ",")[0]
        exige(pantalla().contains(dia), "datos: la fecha «\(dia)» no se lee en la ventana")
        await capturar("88_datos_fichero")
        tecla("i", 34, w, .command)
        exige(await esperar(tope: 3) { m.datosEnFoto == 2 } != nil && m.lineasDatos.contains(filas("Cámara") ?? "?") && m.lineasDatos.contains { $0.contains(filas("Exposición") ?? "?") },
              "datos, la toma: \(m.lineasDatos)")
        await capturar("88_datos_toma")
        tecla("i", 34, w, .command)
        exige(await esperar(tope: 3) { m.datosEnFoto == 0 } != nil && m.lineasDatos.isEmpty && m.documento == documento, "datos: la tercera ⌘I no los quita")

        // El antes encima. Con el revelado por defecto, el antes y el después son la misma foto: la costura no se nota en ningún sitio.
        let rejilla = (1...9).flatMap { y in (1...9).map { x in CGPoint(x: Double(x) / 10, y: Double(y) / 10 + 0.03) } }
        try? await Task.sleep(for: .milliseconds(200))
        let sola = puntosDelLienzo(rejilla)
        tecla("y", 16, w, .option)
        exige(await esperar(tope: 10) { m.comparar && m.apilado && m.original != nil } != nil, "apilado: ⌥Y no compara")
        try? await Task.sleep(for: .milliseconds(300))
        let juntas = puntosDelLienzo(rejilla)
        let peor = zip(sola, juntas).map { a, b in a.count == 3 && b.count == 3 ? zip(a, b).map { abs($0 - $1) }.max()! : 1 }.max() ?? 1
        exige(sola.count == 81 && Set(sola.map { "\($0)" }).count > 10 && peor < 0.02, "apilado: sin ajustes, la parte de arriba no es la de arriba (difieren \(peor))")
        // Con ajustes, arriba la de antes y abajo la de después; y al arrastrar la línea, donde se suelta.
        if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) {
            m.previsualizar(c, enseñado: 2)
            m.confirmar(c, desde: documento)
            _ = await esperar(tope: 5) { m.documentoVisto == m.documento }
        }
        for corte in [0.5, 0.25] {
            if corte != 0.5, let l = lienzo() {
                let x = 0.5 * l.bounds.width
                let puntos = [0.5, 0.4, corte].map { CGPoint(x: x, y: $0 * l.bounds.height) }
                // Con la app detrás, AppKit gasta el primer clic en activarla y el arrastre no llega: entonces, al lienzo directamente.
                if w.isKeyWindow { exige(arrastrarEnVisor(puntos) == nil, "apilado: no se arrastra la línea") } else {
                    for (tipo, p) in zip([NSEvent.EventType.leftMouseDown, .leftMouseDragged, .leftMouseDragged], puntos) {
                        guard let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                         windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { continue }
                        if tipo == .leftMouseDown { l.mouseDown(with: e) } else { l.mouseDragged(with: e) }
                    }
                }
                exige(await esperar(tope: 3) { abs(m.division - corte) < 0.01 } != nil, "apilado: la línea se queda en \(m.division)")
            }
            try? await Task.sleep(for: .milliseconds(300))
            let ahora = puntosDelLienzo(rejilla)
            for (i, p) in rejilla.enumerated() where abs(p.y - corte) > 0.06 && ahora[i].count == 3 {
                let cambia = zip(sola[i], ahora[i]).map { $1 - $0 }.max()!, claro = sola[i].min()! > 0.9
                exige(p.y < corte ? abs(cambia) < 0.02 : claro || cambia > 0.02, "apilado, corte \(corte): en \(p) cambia \(cambia)")
            }
        }
        await capturar("88_apilado")
        tecla("y", 16, w)
        exige(await esperar(tope: 3) { m.comparar && !m.apilado } != nil, "apilado: Y no lo pone a los lados")
        tecla("y", 16, w)
        exige(await esperar(tope: 3) { !m.comparar } != nil, "apilado: la segunda Y no lo quita")
        m.division = 0.5
        await finDeEvento("T088, apilado")
        m.undoManager?.undo()
        await finDeEvento("T088, apilado, deshacer")
        paso("ver_datos_y_apilado_t088", ["lineas": m.lineasDatos.count])
    }

    // MARK: V8

    private func verSoloFoto(_ m: Modelo, _ w: NSWindow) async {
        guard let v = w.contentView else { return }
        func ancho() -> CGFloat { lienzo()?.enclosingScrollView.map { $0.convert($0.bounds, to: nil).width } ?? 0 }
        let antes = ancho(), partida = m.seleccion
        func dentro() async -> Bool { await esperar(tope: 5) { m.soloSeVe && ancho() >= v.bounds.width - 1 } != nil }
        w.makeFirstResponder(nil)
        tecla("f", 3, w)
        exige(await dentro(), "sólo la foto: el visor mide \(ancho()) y la ventana \(v.bounds.width)")
        try? await Task.sleep(for: .milliseconds(500))
        exige(leido(v).isEmpty, "sólo la foto: queda escrito \(leido(v).map(\.texto))")
        if let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) {
            v.cacheDisplay(in: v.bounds, to: rep)
            let c = rep.colorAt(x: 6, y: rep.pixelsHigh / 2), d = rep.colorAt(x: rep.pixelsWide - 6, y: 6)
            exige([c, d].allSatisfy { ($0?.brightnessComponent ?? 1) < 0.01 || $0?.alphaComponent == 0 }, "sólo la foto: el fondo no es negro (\(String(describing: c)), \(String(describing: d)))")
        }
        // La franja del título no es del contenido: la pinta la ventana, y sale de su color.
        exige(w.titlebarAppearsTransparent && w.backgroundColor == .black && w.title.isEmpty && w.subtitle.isEmpty && w.toolbar?.isVisible != true, "sólo la foto: queda la franja del título («\(w.title)», barra \(w.toolbar?.isVisible ?? false))")
        // Y lo que se ve ahí, en el marco de la ventana entera: la captura de siempre es sólo la del contenido.
        if let marco = v.superview, let rep = marco.bitmapImageRepForCachingDisplay(in: marco.bounds) {
            marco.cacheDisplay(in: marco.bounds, to: rep)
            let franja = stride(from: 0.3, through: 0.9, by: 0.1).compactMap { rep.colorAt(x: Int(Double(rep.pixelsWide) * $0), y: 12) }
            exige(franja.count >= 6 && franja.allSatisfy { $0.brightnessComponent < 0.02 && $0.alphaComponent > 0.98 }, "sólo la foto: la franja del título se ve \(franja.first.map { "\($0)" } ?? "-")")
            try? rep.representation(using: .png, properties: [:])?.write(to: dir.appendingPathComponent("88_solo_marco.png"))
        }
        await capturar("88_solo_foto")
        let orden = m.ordenStudio.map(\.id), i = partida.flatMap { orden.firstIndex(of: $0) } ?? 0, atras = i + 1 >= orden.count
        flecha(atras ? 123 : 124, w)
        exige(await esperar(tope: 8) { m.seleccion == orden[atras ? i - 1 : i + 1] && m.editada != nil } != nil && m.soloSeVe, "sólo la foto: la flecha no cambia de foto")
        // Una herramienta trae sus mandos, y al cerrarla se van.
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.revelado != nil }
        await finDeEvento("T088, sólo la foto")
        tecla("r", 15, w)
        exige(await esperar(tope: 5) { m.herramientaRecorte && !m.soloSeVe } != nil, "sólo la foto: el recorte no trae los paneles")
        tecla("\r", 36, w)
        exige(await esperar(tope: 5) { !m.herramientaRecorte && m.soloSeVe } != nil, "sólo la foto: al cerrar el recorte no vuelve")
        tecla("\u{1B}", 53, w)
        exige(await esperar(tope: 2) { !w.titlebarAppearsTransparent && !w.title.isEmpty && w.backgroundColor != .black && w.toolbar?.isVisible == true } != nil, "sólo la foto: la franja del título no vuelve")
        exige(await esperar(tope: 5) { !m.soloFoto && abs(ancho() - antes) < 2 } != nil && m.espacio == .darkroom, "sólo la foto: Esc no devuelve los paneles (\(ancho()) y era \(antes))")
        // F y Esc sin esperar a que acabe la animación, a ritmos al azar: queda lo último que se pidió. Sin volver a pedirlo, el inspector
        // se quedaba como no era 6 de 14 veces, y ninguna si el ritmo era siempre de 100 ms (24-dic).
        for _ in 0..<8 {
            let ritmo = (0..<Int.random(in: 2...5)).map { _ in Int.random(in: 20...450) }
            for ms in ritmo {
                if m.soloFoto, Bool.random() { tecla("\u{1B}", 53, w) } else { tecla("f", 3, w) }
                try? await Task.sleep(for: .milliseconds(ms))
            }
            let sola = ritmo.count % 2 == 1
            try? await Task.sleep(for: .milliseconds(700))
            exige(await esperar(tope: 1.5) { m.soloSeVe == sola && abs(ancho() - (sola ? v.bounds.width : antes)) < 2 } != nil && m.mostrarInspector,
                  "sólo la foto: pulsando a \(ritmo) ms, el visor queda en \(ancho()) (solo \(m.soloSeVe), inspector \(m.mostrarInspector))")
            if m.soloFoto { m.alternarSoloFoto() }
            try? await Task.sleep(for: .milliseconds(700))
        }
        // Lo mismo con el inspector a secas.
        for veces in [2, 3] {
            for _ in 0..<veces {
                m.mostrarInspector.toggle()
                try? await Task.sleep(for: .milliseconds(100))
            }
            try? await Task.sleep(for: .milliseconds(1000))
            let oculto = veces == 3
            exige(m.mostrarInspector == !oculto && (ancho() > antes + 200) == oculto, "inspector: \(veces) cambios seguidos lo dejan \(m.mostrarInspector), visor \(ancho())")
        }
        m.mostrarInspector = true
        try? await Task.sleep(for: .milliseconds(700))
        // Desde Studio, y de vuelta a Studio.
        m.espacio = .studio
        await finDeEvento("T088, Studio")
        w.makeFirstResponder(nil)
        tecla("f", 3, w)
        let entro = await dentro()
        exige(entro, "sólo la foto, desde Studio: no llega (se ve \(m.soloSeVe), ancho \(ancho()) de \(v.bounds.width))")
        await capturar("88_solo_desde_studio")
        tecla("f", 3, w)
        exige(await esperar(tope: 5) { !m.soloFoto && m.espacio == .studio } != nil, "sólo la foto: F no vuelve a Studio")
        if let p = partida { await m.seleccionar(p) }
        paso("ver_solo_foto_t088", ["ancho": Double(antes)])
    }

    // MARK: V4 y V5

    private func verRejilla(_ m: Modelo, _ b: BibliotecaMotor, _ w: NSWindow) async {
        let carpeta = dir.appendingPathComponent("rejilla")
        try? FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
        var urls: [URL] = []
        for k in 0..<23 {
            guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 60, pixelsHigh: 40, bitsPerSample: 8, samplesPerPixel: 3, hasAlpha: false, isPlanar: false,
                                             colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0), let px = rep.bitmapData else { continue }
            for i in 0..<(rep.bytesPerRow * 40) { px[i] = UInt8((i * (k + 3)) % 251) }
            let u = carpeta.appendingPathComponent(String(format: "rejilla_%02d.png", k))
            try? rep.representation(using: .png, properties: [:])?.write(to: u)
            urls.append(u)
        }
        await m.importar(urls)
        let suyas = m.fotos.filter { $0.nombre.hasPrefix("rejilla_") }.map(\.id)
        guard suyas.count == 23, let rollo = try? b.crearCarrete(DatosCarrete(name: "Rejilla")) else { return exige(false, "rejilla: hay \(suyas.count) fotos") }
        for (k, id) in suyas.prefix(9).enumerated() { _ = try? b.colocar(foto: id, carrete: rollo.id, numero: Int64(k + 1)) }
        m.recargarBiblioteca()
        m.espacio = .studio
        // Lo que se mide es la rejilla ya puesta: la de antes de colocar el carrete aún puede decir dónde estaba.
        m.tamanoMiniaturas = 320
        try? await Task.sleep(for: .milliseconds(600))
        MedidaVistas.sitios = [:]
        MedidaVistas.apunta = true
        defer {
            MedidaVistas.apunta = false
            m.borrarCarrete(rollo)
            m.tamanoMiniaturas = Cuadricula.tamanoInicial
            UserDefaults.standard.removeObject(forKey: Modelo.claveTamano)
        }
        w.makeFirstResponder(nil)
        var saltos = 0, movidas = 0, columnas: Set<Int> = []
        for t in [200.0, 240, 280] {
            m.tamanoMiniaturas = t
            _ = await esperar(tope: 3) { !MedidaVistas.sitios.isEmpty }
            try? await Task.sleep(for: .milliseconds(400))
            columnas.insert(m.columnasRejilla)
            await m.seleccionar(suyas[1])
            m.irEnLaRejilla(suyas[1])
            try? await Task.sleep(for: .milliseconds(300))
            // Hacia abajo hasta el final y de vuelta: cada vez, la de justo debajo en la ventana, y a la vista.
            for codigo in [UInt16(125), 126] {
                for _ in 0..<40 {
                    guard let a = m.seleccion, MedidaVistas.sitios[a] != nil else { exige(false, "rejilla: la activa no está puesta"); break }
                    let grupo = m.gruposRejilla.firstIndex { $0.contains(a) }
                    flecha(codigo, w)
                    _ = await esperar(tope: 0.6) { m.seleccion != a && m.editada != nil }
                    guard let va = m.seleccion, va != a else { break }
                    movidas += 1
                    try? await Task.sleep(for: .milliseconds(60))
                    guard let sitio = MedidaVistas.sitios[va], let suyo = MedidaVistas.sitios[a] else { exige(false, "rejilla: \(va) no está puesta"); continue }
                    let otro = m.gruposRejilla.firstIndex { $0.contains(va) } != grupo
                    if otro { saltos += 1 }
                    let baja = sitio.minY - suyo.minY
                    let bien = codigo == 125 ? baja > 1 && (otro || baja < suyo.height * 1.6 + 20) : baja < -1 && (otro || -baja < suyo.height * 1.6 + 20)
                    exige(bien && sitio.minX <= suyo.minX + 1, "rejilla a \(t): \(codigo == 125 ? "↓" : "↑") de \(suyo) a \(sitio)")
                    // La misma columna, o la última de una fila más corta.
                    if abs(sitio.minX - suyo.minX) > 1 {
                        let ids = m.gruposRejilla.first { $0.contains(va) } ?? []
                        exige(ids.last == va, "rejilla a \(t): cambia de columna sin ser la última (\(suyo) a \(sitio))")
                    }
                    let alto = w.contentView?.bounds.height ?? 0
                    let aLaVista = await esperar(tope: 1) { MedidaVistas.sitios[va].map { $0.minY >= -1 && $0.maxY <= alto + 1 } ?? false } != nil
                    exige(aLaVista, "rejilla a \(t): la elegida queda en \(String(describing: MedidaVistas.sitios[va])), fuera de la ventana (\(alto))")
                }
            }
        }
        exige(movidas > 20 && saltos >= 3 && columnas.count >= 2, "rejilla: \(movidas) pasos, \(saltos) saltos de carrete, columnas \(columnas)")
        // ⌘+ y ⌘−: el tamaño, y se recuerda.
        m.tamanoMiniaturas = 200
        tecla("+", 30, w, .command)
        exige(await esperar(tope: 2) { m.tamanoMiniaturas == 240 } != nil && Modelo.tamanoGuardado() == 240, "rejilla: ⌘+ deja \(m.tamanoMiniaturas), guardado \(Modelo.tamanoGuardado())")
        try? await Task.sleep(for: .milliseconds(300))
        await capturar("88_rejilla")
        tecla("-", 27, w, .command)
        exige(await esperar(tope: 2) { m.tamanoMiniaturas == 200 } != nil && Modelo.claveTamano.hasPrefix("guion."), "rejilla: ⌘− deja \(m.tamanoMiniaturas)")

        // V5: los originales de las elegidas que están en su sitio.
        var pedidas: [[URL]] = []
        let deVerdad = m.abrirFinder
        m.abrirFinder = { pedidas.append($0) }
        defer { m.abrirFinder = deVerdad }
        await m.pulsar(suyas[0], [])
        await m.pulsar(suyas[2], .command)
        _ = await esperar(tope: 5) { m.seleccion == suyas[2] && m.editada != nil }
        m.enseñarEnElFinder()
        exige(pedidas == [[urls[0], urls[2]].map(\.standardizedFileURL)] || pedidas.first?.map(\.lastPathComponent) == ["rejilla_00.png", "rejilla_02.png"], "Finder: se piden \(pedidas)")
        let fuera = carpeta.appendingPathComponent("fuera.png")
        try? FileManager.default.moveItem(at: urls[0], to: fuera)
        m.enseñarEnElFinder()
        exige(pedidas.last?.map(\.lastPathComponent) == ["rejilla_02.png"], "Finder: con una que falta se piden \(pedidas.last ?? [])")
        await m.pulsar(suyas[0], [])
        m.mirarOriginales()
        exige(await esperar(tope: 5) { m.faltan.contains(suyas[0]) && m.originalesALaVista.isEmpty } != nil, "Finder: se ofrece una que no está")
        try? FileManager.default.moveItem(at: fuera, to: urls[0])
        m.mirarOriginales()
        _ = await esperar(tope: 5) { m.faltan.isEmpty }
        paso("ver_rejilla_t088", ["pasos": movidas, "saltos": saltos, "columnas": columnas.sorted()])
    }
}
