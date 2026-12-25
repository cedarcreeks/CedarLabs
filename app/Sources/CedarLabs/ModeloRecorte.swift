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
    /// El documento al empezar: a él vuelve deshacer.
    let anterior: Documento
    /// De donde parte: el mismo, o el del recuadro de la proporción recordada en una foto sin recortar (T030).
    let base: DocumentoRevelado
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
    /// Lo que hace, para el cursor.
    var pulsacion: PulsacionRecorte? {
        switch tipo {
        case let .asa(i): .asa(i)
        case .girar: .girar
        case .deslizador, .linea: nil
        }
    }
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
        monitorRecorte = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
            let suya = MainActor.assumeIsolated { self?.teclaRecorte(e) ?? false }
            return suya ? nil : e
        }
    }

    /// Atiende una tecla de la herramienta; devuelve si era suya.
    func teclaRecorte(_ e: NSEvent) -> Bool {
        if e.type == .keyUp {
            guard pulsacion?.id == Self.idAsa, (123...126).contains(e.keyCode) else { return false }
            acabarPulsacion()
            return true
        }
        // Mantener una flecha es un paso; cualquier otra tecla lo cierra antes de hacer lo suyo.
        if pulsacion?.id == Self.idAsa, !e.isARepeat { acabarPulsacion() }
        guard herramientaRecorte, !hojaDelante, e.window?.attachedSheet == nil else { return false }
        if let campo = e.window?.firstResponder as? NSTextView, campo.isEditable { return false }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .option, .control]) else { return false }
        if teclaDeAsa(e, mayusculas: mods.contains(.shift)) { return true }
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
            recorteHecho()
        }
        return true
    }

    /// Tab, las flechas y Esc sobre las asas (T030; `crop_keys` de Lightcraft). Sin ninguna elegida, ← y → siguen siendo la foto
    /// anterior y la siguiente. Con el acceso total por teclado de macOS, Tab empieza y acaba donde siempre: sólo recorre las asas
    /// si ya hay una elegida, y tras la última sigue por la ventana.
    private func teclaDeAsa(_ e: NSEvent, mayusculas: Bool) -> Bool {
        guard !herramientaEnderezar, let v = vistaRecorte else { return false }
        switch e.keyCode {
        case 48:
            let todo = NSApp.isFullKeyboardAccessEnabled, o = v.ordenAsas
            if todo, asaElegida == nil { return false }
            if todo, asaElegida == (mayusculas ? o.first : o.last) {
                elegirAsa(nil)
                return false
            }
            elegirControl(nil)
            elegirAsa(v.asaSiguiente(de: asaElegida, atras: mayusculas))
        case 53 where asaElegida != nil: elegirAsa(nil)
        case 123...126:
            guard let asa = asaElegida else { return false }
            let n = mayusculas ? 10.0 : 1.0
            moverAsa(asa, dx: e.keyCode == 123 ? -n : e.keyCode == 124 ? n : 0, dy: e.keyCode == 126 ? -n : e.keyCode == 125 ? n : 0)
        default: return false
        }
        return true
    }

    func elegirAsa(_ asa: Int?) {
        if pulsacion?.id == Self.idAsa { acabarPulsacion() }
        if asaElegida != asa { asaElegida = asa }
        if asa != nil { elegirPuntoCurva(nil) }
    }

    /// Una flecha: lo que arrastrar esa asa con el ratón (`moverGestoRecorte`), en una vista de 1 × 1. Mantenida, el arrastre crece
    /// desde donde empezó, como el del ratón, y es un solo paso de deshacer.
    private func moverAsa(_ asa: Int, dx: Double, dy: Double) {
        if gestoRecorte == nil {
            guard let v = vistaRecorte, let r = recorteSugerido ?? revelado, let i = info,
                  let s = try? r.alRecorte(v.lugar(asa: asa), angulo: v.angulo, ancho: i.width, alto: i.height) else { return }
            gestoRecorte = GestoRecorte(tipo: .asa(asa), anterior: documento, base: r, desde: s, rect: v.rect, angulo: v.angulo, volteo: v.volteo,
                                        pivote: .zero, ultimo: 0)
            pulsacion = Pulsacion(id: Self.idAsa, antes: documento)
            teclaDeAsa = (v, v.lugar(asa: asa))
        }
        guard var t = teclaDeAsa else { return }
        let p = t.vista.pasoAsa(asa, dx: dx, dy: dy)
        t.sitio = CGPoint(x: t.sitio.x + p.dx, y: t.sitio.y + p.dy)
        teclaDeAsa = t
        moverGestoRecorte(a: t.sitio, lienzo: CGSize(width: 1, height: 1))
        cerrarPulsacionSola()
    }

    /// Intro, «Hecho» o el doble clic: el recuadro sugerido que se está viendo se queda, y la herramienta se cierra.
    func recorteHecho() {
        if let s = recorteSugerido { confirmar(.proceso2(s), desde: documento, nombre: "Proporción") }
        herramientaRecorte = false
    }

    func ordenRecorte(_ orden: String, _ parametros: [String: Any] = [:], nombre: String) {
        guard var r = revelado, let i = info else { return }
        var parametros = parametros
        if let s = recorteSugerido {
            switch orden {
            // Quitar el candado de un recuadro que sólo está sugerido es dejar la foto como estaba.
            case "crop.aspect" where parametros["aspect"] as? String == "toggle": parametros = ["aspect": "free"]
            case "crop.rotateAspect", "crop.straighten": r = s
            default: break
            }
        }
        do {
            let nuevo = try r.recortando(orden, try Modelo.json(parametros), ancho: i.width, alto: i.height)
            confirmar(.proceso2(nuevo), desde: documento, nombre: nombre)
            avisoRecorte = nil
            switch orden {
            case "crop.aspect" where parametros["aspect"] as? String == "original": proporcionRecordada = .original
            case "crop.aspect", "crop.rotateAspect": proporcionRecordada = try nuevo.vistaRecorte(ancho: i.width, alto: i.height).recordada
            case "crop.reset": proporcionRecordada = nil
            default: break
            }
        } catch { avisoRecorte = "\(nombre): \(error)" }
    }

    /// Pulsar en el visor con la herramienta abierta, en `p` de un lienzo de `tam`; `tolerancia`, 12 px de pantalla en
    /// unidades del lienzo. Un doble clic dentro del recorte (no en un asa) la cierra, como Intro. Con la herramienta de
    /// enderezar, o con ⌘, se dibuja una línea de nivel (`straighten_overlay` de Lightcraft); con la de enderezar, el doble
    /// clic es «Auto».
    func empezarGestoRecorte(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat, clics: Int = 1, comando: Bool = false) {
        acabarPulsacion()
        guard herramientaRecorte, let v = vistaRecorte, let r = recorteSugerido ?? revelado, let i = info, tam.width > 0, tam.height > 0
        else { return }
        if herramientaEnderezar || comando {
            if clics >= 2 {
                if herramientaEnderezar && !comando {
                    herramientaEnderezar = false
                    autoEnderezar()
                }
                return
            }
            gestoRecorte = GestoRecorte(tipo: .linea(sostenida: !herramientaEnderezar), anterior: documento, base: r, desde: .zero,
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
            if que == .asa(8) { recorteHecho() }
            return
        }
        let c = v.centro(en: tam)
        let tipo: GestoRecorte.Tipo = if case let .asa(h) = que { .asa(h) } else { .girar }
        gestoRecorte = GestoRecorte(tipo: tipo, anterior: documento, base: r, desde: s, rect: v.rect, angulo: v.angulo, volteo: v.volteo,
                                    pivote: c, ultimo: atan2(Double(p.y - c.y), Double(p.x - c.x)))
        girandoRecorte = tipo == .girar
        // La que se pulsa es la que afinan luego las flechas.
        if case let .asa(h) = tipo { asaElegida = h } else { asaElegida = nil }
        avisoRecorte = nil
    }

    /// Arrastrar hasta `p`: el asa va con el puntero (con ⇧, manteniendo la forma del recorte) o el recorte gira.
    func moverGestoRecorte(a p: CGPoint, lienzo tam: CGSize, mayusculas: Bool = false) {
        guard var g = gestoRecorte, let i = info, tam.width > 0, tam.height > 0 else { return }
        let base = g.base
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
        letreroRecorte = switch g.tipo {
        case .girar: vistaRecorte.map { GiroRecorte.texto($0.angulo) }
        case .asa(0...7): vistaRecorte?.textoTamano
        default: nil
        }
    }

    /// Soltar: lo que dejó el gesto queda como un paso de deshacer (ninguno si no cambió nada).
    func terminarGestoRecorte() {
        guard let g = gestoRecorte else { return }
        gestoRecorte = nil
        girandoRecorte = false
        letreroRecorte = nil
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
        // Contra el borde de la foto, Lightcraft devuelve a veces el mismo recorte con un resto de redondeo (5,7·10⁻¹⁷ del ancho,
        // medido el 23-dic): sería un paso de deshacer que no deshace nada.
        if case .asa = g.tipo, let v = vistaRecorte, v.angulo == g.angulo, zip(v.rect, g.rect).allSatisfy({ abs($0 - $1) < 1e-9 }) {
            previsualizar(g.anterior)
        }
        confirmar(documento, desde: g.anterior, nombre: g.nombre)
        ponerVistaRecorte()
    }

    /// El deslizador del ángulo: cada valor, desde el recorte que había al empezar a arrastrarlo (el `from` de Lightcraft).
    func anguloRecorte(_ a: Double) {
        if gestoRecorte?.tipo != .deslizador {
            guard let v = vistaRecorte, let r = recorteSugerido ?? revelado else { return }
            gestoRecorte = GestoRecorte(tipo: .deslizador, anterior: documento, base: r, desde: .zero, rect: v.rect, angulo: v.angulo,
                                        volteo: v.volteo, pivote: .zero, ultimo: 0)
        }
        guard let g = gestoRecorte else { return }
        pasoGestoRecorte(g.base, "crop.straighten", ["angle": (min(max(a, -45), 45) * 100).rounded() / 100,
                                                   "from": ["rect": g.rect, "angle": g.angulo]])
    }

    private func pasoGestoRecorte(_ base: DocumentoRevelado, _ orden: String, _ parametros: [String: Any]) {
        guard let i = info else { return }
        do {
            previsualizar(.proceso2(try base.recortando(orden, try Modelo.json(parametros), ancho: i.width, alto: i.height)))
            avisoRecorte = nil
        } catch {
            // Un paso que el motor rechaza deja el recorte en el último que aceptó, y se dice por qué.
            avisoRecorte = frase(error)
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
}
