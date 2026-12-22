import AppKit
import CedarKit
import Foundation

/// Un gesto de la herramienta de recorte (I13.5, G3, DT046), como los de Lightcraft en su estilo por defecto
/// (`ui-egui/src/panels/detail/crop.rs`, `CropView`): arrastrar un asa (0–3 las esquinas; 4–7 los lados: arriba, derecha,
/// abajo, izquierda; 8 el recorte entero), girar desde fuera del recorte, o el deslizador del ángulo. Cada paso se calcula
/// desde el recorte del principio (el `start` y el `from` de Lightcraft), no desde el paso anterior, y el gesto entero es
/// un paso de deshacer.
struct GestoRecorte {
    /// `linea`: la herramienta de enderezar (G4), o arrastrar con ⌘ dentro de la de recorte (`sostenida`: la herramienta de
    /// enderezar no estaba abierta, y no se cierra al soltar).
    enum Tipo: Equatable { case asa(Int), girar, deslizador, linea(sostenida: Bool) }
    let tipo: Tipo
    /// El documento al empezar.
    let anterior: Documento
    /// Donde se pulsó, en coordenadas del recorte (el `press_origin` de Lightcraft llevado al recorte).
    let desde: CGPoint
    /// El recorte y su ángulo al empezar.
    let rect: [Double]
    let angulo: Double
    let volteo: [Bool]
    /// Girar: el centro del recorte en el lienzo, el último ángulo del puntero alrededor de él y lo girado (radianes).
    let pivote: CGPoint
    var ultimo: Double
    var giro: Double = 0
    /// Unidades del lienzo por punto de pantalla (la línea de enderezar cuenta su largo en pantalla).
    var escala: CGFloat = 1
    var nombre: String {
        switch tipo {
        case .asa(8): "Mover el recorte"
        case .girar, .deslizador, .linea: "Enderezar"
        case .asa: "Recortar"
        }
    }
}

extension Modelo {
    /// Las proporciones del menú (las de Lightcraft).
    static let proporciones: [ProporcionRecorte] = (try? ProporcionRecorte.lista()) ?? []
    /// Las guías de composición, en el orden en que las recorre O (el de `view.cropOverlay` de Lightcraft).
    static let guias: [GuiaRecorte] = (try? GuiaRecorte.lista()) ?? []

    /// Una orden de recorte suelta (un botón, un menú, una tecla): un paso de deshacer con su nombre.
    /// Las teclas propias de la herramienta (O, ⇧O, A, X e Intro), las atiende ella mientras está abierta, como el panel de
    /// recorte de Lightcraft, y no la barra de menús: SwiftUI no rehace los menús de la barra con la app sin foco (medido el
    /// 19-dic: tras abrir la herramienta, «Cambiar la guía» seguía desactivada) y con ella sólo se sabe que los rehace al
    /// abrirlos (X9). Los menús siguen enseñando las teclas. Pasan de largo con una hoja delante, con un campo de texto
    /// editándose o con ⌘, ⌥ o ⌃ (DT046).
    func teclasRecorte(_ abierta: Bool) {
        if let m = monitorRecorte {
            NSEvent.removeMonitor(m)
            monitorRecorte = nil
        }
        guard abierta else { return }
        monitorRecorte = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
            let suya = MainActor.assumeIsolated { self?.teclaRecorte(e) ?? false }
            return suya ? nil : e
        }
    }

    /// Atiende una tecla de la herramienta; devuelve si era suya.
    func teclaRecorte(_ e: NSEvent) -> Bool {
        guard herramientaRecorte, !hojaDelante, e.window?.attachedSheet == nil else { return false }
        if let campo = e.window?.firstResponder as? NSTextView, campo.isEditable { return false }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .option, .control]) else { return false }
        let letra = e.charactersIgnoringModifiers?.lowercased() ?? ""
        switch (letra, mods.contains(.shift)) {
        case ("o", false): siguienteGuia()
        case ("o", true): siguienteOrientacionGuia()
        case ("a", false): ordenRecorte("crop.aspect", ["aspect": "toggle"], nombre: "Bloquear la proporción")
        case ("x", false):
            guard vistaRecorte?.proporcion != nil else { return false }
            ordenRecorte("crop.rotateAspect", nombre: "Girar la proporción")
        default:
            // Intro (36) y el Intro del teclado numérico (76)
            guard !mods.contains(.shift), e.keyCode == 36 || e.keyCode == 76 else { return false }
            herramientaRecorte = false
        }
        return true
    }

    func ordenRecorte(_ orden: String, _ parametros: [String: Any] = [:], nombre: String) {
        guard let r = revelado, let i = info else { return }
        do {
            let nuevo = try r.recortando(orden, try Modelo.json(parametros), ancho: i.width, alto: i.height)
            confirmar(.proceso2(nuevo), desde: documento, nombre: nombre)
            avisoRecorte = nil
        } catch { avisoRecorte = "\(nombre): \(Modelo.mensaje(error))" }
    }

    /// Pulsar en el visor con la herramienta abierta, en `p` de un lienzo de `tam`; `tolerancia`, 12 px de pantalla en
    /// unidades del lienzo. Un doble clic dentro del recorte (no en un asa) la cierra, como Intro. Con la herramienta de
    /// enderezar, o con ⌘, se dibuja una línea de nivel (`straighten_overlay` de Lightcraft); con la de enderezar, el doble
    /// clic es «Auto».
    func empezarGestoRecorte(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat, clics: Int = 1, comando: Bool = false) {
        guard herramientaRecorte, let v = vistaRecorte, let r = revelado, let i = info, tam.width > 0, tam.height > 0
        else { return }
        if herramientaEnderezar || comando {
            if clics >= 2 {
                if herramientaEnderezar && !comando {
                    herramientaEnderezar = false
                    autoEnderezar()
                }
                return
            }
            gestoRecorte = GestoRecorte(tipo: .linea(sostenida: !herramientaEnderezar), anterior: documento, desde: .zero,
                                        rect: v.rect, angulo: v.angulo, volteo: v.volteo, pivote: p, ultimo: 0,
                                        escala: tolerancia / 12)
            lineaEnderezar = [p, p]
            avisoRecorte = nil
            return
        }
        let n = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
        guard let s = try? r.alRecorte(n, angulo: v.angulo, ancho: i.width, alto: i.height) else { return }
        let que = v.pulsacion(en: p, tam: tam, tolerancia: tolerancia, dentro: v.contiene(s))
        if clics >= 2 {
            if que == .asa(8) { herramientaRecorte = false }
            return
        }
        let c = v.centro(en: tam)
        let tipo: GestoRecorte.Tipo = if case let .asa(h) = que { .asa(h) } else { .girar }
        gestoRecorte = GestoRecorte(tipo: tipo, anterior: documento, desde: s, rect: v.rect, angulo: v.angulo, volteo: v.volteo,
                                    pivote: c, ultimo: atan2(Double(p.y - c.y), Double(p.x - c.x)))
        girandoRecorte = tipo == .girar
        avisoRecorte = nil
    }

    /// Arrastrar hasta `p`: el asa va con el puntero (con ⇧, manteniendo la forma del recorte) o el recorte gira.
    func moverGestoRecorte(a p: CGPoint, lienzo tam: CGSize, mayusculas: Bool = false) {
        guard var g = gestoRecorte, case let .proceso2(base) = g.anterior, let i = info, tam.width > 0, tam.height > 0 else { return }
        let orden: String, parametros: [String: Any]
        switch g.tipo {
        case let .asa(h):
            let n = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
            guard let a = try? base.alRecorte(n, angulo: g.angulo, ancho: i.width, alto: i.height) else { return }
            orden = "crop.drag"
            parametros = ["handle": h, "from": [g.desde.x, g.desde.y], "to": [a.x, a.y], "start": g.rect, "keepRatio": mayusculas]
        case .girar:
            let a = atan2(Double(p.y - g.pivote.y), Double(p.x - g.pivote.x))
            g.giro += GiroRecorte.arcoCorto(a - g.ultimo)
            g.ultimo = a
            gestoRecorte = g
            orden = "crop.straighten"
            parametros = ["angle": GiroRecorte.angulo(desde: g.angulo, giro: g.giro, volteo: g.volteo),
                          "from": ["rect": g.rect, "angle": g.angulo]]
        case .deslizador:
            return
        case .linea:
            lineaEnderezar = [g.pivote, p]
            return
        }
        pasoGestoRecorte(base, orden, parametros)
    }

    /// Soltar: lo que dejó el gesto queda como un paso de deshacer (ninguno si no cambió nada).
    func terminarGestoRecorte() {
        guard let g = gestoRecorte else { return }
        gestoRecorte = nil
        girandoRecorte = false
        if case let .linea(sostenida) = g.tipo {
            let l = lineaEnderezar
            lineaEnderezar = nil
            // Una línea de 8 puntos de pantalla o menos es un clic (como el umbral de arrastre de egui en Lightcraft): ni
            // endereza ni cierra la herramienta, que espera el segundo clic del «Auto».
            guard let l, l.count == 2, hypot(l[1].x - l[0].x, l[1].y - l[0].y) / g.escala > 8 else { return }
            let grados = atan2(Double(l[1].y - l[0].y), Double(l[1].x - l[0].x)) * 180 / .pi
            ordenRecorte("crop.straighten", ["angle": GiroRecorte.conLinea(grados: grados, volteo: g.volteo)], nombre: g.nombre)
            if !sostenida { herramientaEnderezar = false }
            return
        }
        confirmar(documento, desde: g.anterior, nombre: g.nombre)
    }

    /// El deslizador del ángulo: cada valor, desde el recorte que había al empezar a arrastrarlo (el `from` de Lightcraft).
    func anguloRecorte(_ a: Double) {
        if gestoRecorte?.tipo != .deslizador {
            guard let v = vistaRecorte else { return }
            gestoRecorte = GestoRecorte(tipo: .deslizador, anterior: documento, desde: .zero, rect: v.rect, angulo: v.angulo,
                                        volteo: v.volteo, pivote: .zero, ultimo: 0)
        }
        guard let g = gestoRecorte, case let .proceso2(base) = g.anterior else { return }
        pasoGestoRecorte(base, "crop.straighten", ["angle": (min(max(a, -45), 45) * 100).rounded() / 100,
                                                   "from": ["rect": g.rect, "angle": g.angulo]])
    }

    private func pasoGestoRecorte(_ base: DocumentoRevelado, _ orden: String, _ parametros: [String: Any]) {
        guard let i = info else { return }
        do {
            previsualizar(.proceso2(try base.recortando(orden, try Modelo.json(parametros), ancho: i.width, alto: i.height)))
            avisoRecorte = nil
        } catch {
            // Un paso que el motor rechaza deja el recorte en el último que aceptó, y se dice por qué.
            avisoRecorte = Modelo.mensaje(error)
        }
    }

    /// La siguiente guía (O), en el orden de Lightcraft; y su orientación (⇧O), que refleja el triángulo y la espiral.
    func siguienteGuia() {
        let ids = Modelo.guias.map(\.id)
        guard let i = ids.firstIndex(of: guiaRecorte) else { guiaRecorte = ids.first ?? "thirds"; return }
        guiaRecorte = ids[(i + 1) % ids.count]
    }
    func siguienteOrientacionGuia() { orientacionGuia = (orientacionGuia + 1) % 4 }

    static func json(_ p: [String: Any]) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: p, options: [.sortedKeys]), as: UTF8.self)
    }
    static func mensaje(_ e: Error) -> String { (e as? CedarError)?.mensaje ?? "\(e)" }
}
