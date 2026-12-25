import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// La perspectiva guiada (T034): se dibujan hasta cuatro líneas sobre lo que en la realidad es vertical u horizontal, y la foto se
/// endereza para que lo sean. La cuenta es la de Lightcraft, en el motor. Mientras se arrastra sólo se mueve la línea: si la foto se
/// enderezase a la vez, se iría de debajo del puntero.
extension Modelo {
    static let pasoLineas = "Perspectiva guiada"

    /// Si las líneas se dibujan y se cogen sobre la foto.
    var manosLineas: Bool { herramientaLineas && esRevelado && !mostrandoAntes }

    /// Al abrir la herramienta se cierran las demás; su sección tiene que estar a la vista, que es donde está lo que hay que saber.
    func lineasAbiertasOCerradas() {
        gestoLinea = nil
        elegirLinea(nil)
        if let v = monitorLineas {
            NSEvent.removeMonitor(v)
            monitorLineas = nil
        }
        if herramientaLineas {
            (cuentagotas, ajusteEnFoto, herramientaRecorte, herramientaRetocar) = (nil, nil, false, false)
            if verAntes { verAntes = false }
            if comparar { comparar = false }
            dibujarMascara(nil)
            desplegadas.insert(Self.seccionGeometria)
            monitorLineas = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
                let suya = MainActor.assumeIsolated { self?.teclaLineas(e) ?? false }
                return suya ? nil : e
            }
        }
        manosAlDia()
        ponerVistaLineas()
    }

    /// Deja la perspectiva en guiada, con las líneas que ya tuviera, y saca la herramienta de dibujarlas.
    func perspectivaGuiada() {
        guard revelado != nil else { return }
        if vistaRecorte?.perspectiva != Self.modoGuiado { ordenRecorte("geometry.guides", ["add": true], nombre: Self.pasoLineas) }
        herramientaLineas = true
    }

    /// Lo que falta por dibujar, y cómo se maneja.
    var queDibujar: String {
        switch vistaLineas.count {
        case 0: "Arrastra una línea sobre algo que en la realidad sea vertical u horizontal: una esquina, una cornisa."
            + (yaInclinada ? " El ángulo del recorte y los deslizadores de girar y de perspectiva volverán a cero." : "")
        case 1: "Con una línea la foto sólo se nivela. Con dos verticales, o dos horizontales, se corrige la perspectiva."
        case 2, 3: "Caben hasta cuatro. Las flechas afinan el extremo elegido, Tab pasa al siguiente y Supr quita la línea."
        default: "Ya hay cuatro: si dibujas otra, se va la primera."
        }
    }

    private var yaInclinada: Bool {
        vistaRecorte.map { $0.angulo != 0 } == true
            || ["geometry.vertical", "geometry.horizontal", "geometry.rotate"].contains { valorDocumento($0).map { $0 != 0 } == true }
    }

    func quitarLineas() {
        elegirLinea(nil)
        ordenRecorte("geometry.guides", ["guides": [Any]()], nombre: "Quitar las líneas")
    }

    /// Las líneas del documento, donde se ven; ninguna si la perspectiva no es la guiada.
    func ponerVistaLineas() {
        let v = info.flatMap { i in vistaRecorte?.perspectiva == Self.modoGuiado ? try? revelado?.vistaLineas(ancho: i.width, alto: i.height) : nil } ?? []
        if v != vistaLineas { vistaLineas = v }
        if let e = lineaElegida, e.linea >= v.count { elegirLinea(nil) }
    }

    func elegirLinea(_ a: AgarreLinea?) {
        guard a != lineaElegida else { return }
        if pulsacion?.id == Self.pasoLineas { acabarPulsacion() }
        lineaElegida = a
        if a != nil {
            elegirControl(nil)
            elegirPuntoCurva(nil)
        }
    }

    /// Lo que se ve: las del documento y, durante un arrastre, la que se está dibujando o moviendo.
    var lineasALaVista: [LineaPerspectiva] {
        guard let g = gestoLinea, g.movido else { return vistaLineas }
        var v = vistaLineas
        if let a = g.agarre, let e = a.extremo, v.indices.contains(a.linea) { v[a.linea][e] = g.hasta } else { v.append(LineaPerspectiva(a: g.desde, b: g.hasta)) }
        return v
    }

    func agarreLinea(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat) -> AgarreLinea? {
        guard manosLineas, let r = revelado, let i = info, tam.width > 0, tam.height > 0 else { return nil }
        return try? r.agarreLinea(en: CGPoint(x: p.x / tam.width, y: p.y / tam.height), lienzo: tam, tolerancia: tolerancia, ancho: i.width, alto: i.height)
    }

    func empezarLinea(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat) {
        guard manosLineas, tam.width > 0, tam.height > 0 else { return }
        if pulsacion?.id == Self.pasoLineas { acabarPulsacion() }
        let q = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
        gestoLinea = GestoDeLinea(agarre: agarreLinea(en: p, lienzo: tam, tolerancia: tolerancia), desde: q, hasta: q)
    }

    func moverLinea(a p: CGPoint, lienzo tam: CGSize, escala: CGFloat) {
        guard var g = gestoLinea, tam.width > 0, tam.height > 0 else { return }
        let q = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
        // Un clic con pulso no mueve ni dibuja nada: hacen falta 3 px de pantalla.
        guard g.movido || hypot((q.x - g.desde.x) * tam.width, (q.y - g.desde.y) * tam.height) >= 3 * escala else { return }
        // Desde el medio de una línea se dibuja otra; la de debajo se elige con un clic.
        if !g.movido, g.agarre?.extremo == nil { g.agarre = nil }
        (g.movido, g.hasta) = (true, q)
        gestoLinea = g
        if let a = g.agarre { elegirLinea(a) }
    }

    func terminarLinea() {
        guard let g = gestoLinea else { return }
        gestoLinea = nil
        guard g.movido else {
            // En el medio de una, el extremo más cercano, que es el que mueven las flechas.
            guard let a = g.agarre else { return elegirLinea(nil) }
            let l = vistaLineas.indices.contains(a.linea) ? vistaLineas[a.linea] : nil
            let lejos = { (p: CGPoint?) in p.map { hypot($0.x - g.desde.x, $0.y - g.desde.y) } ?? .infinity }
            return elegirLinea(AgarreLinea(linea: a.linea, extremo: a.extremo ?? (lejos(l?.b) < lejos(l?.a) ? 1 : 0)))
        }
        let antes = vistaLineas.count
        guard cambiarLineas(g.agarre.map { .mover($0, a: g.hasta) } ?? .dibujar(g.desde, g.hasta)), g.agarre == nil else { return }
        // La recién dibujada queda elegida, para afinarla con las flechas.
        elegirLinea(AgarreLinea(linea: min(antes, vistaLineas.count - 1), extremo: 1))
    }

    /// Un cambio de las líneas, en un paso de deshacer; devuelve si cambió algo.
    @discardableResult
    private func cambiarLineas(_ g: DocumentoRevelado.GestoLinea, nombre: String = pasoLineas) -> Bool {
        guard let r = revelado, let i = info else { return false }
        do {
            let d = try r.conLinea(g, ancho: i.width, alto: i.height), anterior = documento
            guard .proceso2(d) != anterior else { return false }
            confirmar(.proceso2(d), desde: anterior, nombre: nombre)
            return true
        } catch {
            aviso = "\(Self.pasoLineas): \(error)"
            return false
        }
    }

    /// Una tecla con la herramienta abierta; devuelve si era suya. Las flechas mueven el extremo elegido (⇧, de diez en diez), Tab pasa
    /// al siguiente, Supr quita la línea, y Intro y Esc guardan la herramienta.
    func teclaLineas(_ e: NSEvent) -> Bool {
        let flecha = (123...126).contains(e.keyCode), mia = pulsacion?.id == Self.pasoLineas
        if e.type == .keyUp {
            guard mia, flecha else { return false }
            acabarPulsacion()
            return true
        }
        // Con un deslizador elegido, las teclas son suyas.
        guard manosLineas, controlElegido == nil, puntoCurva == nil, espacio == .darkroom, !hojaDelante, let w = e.window, w.attachedSheet == nil, !w.isSheet else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        if mia, !e.isARepeat { acabarPulsacion() }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .control, .option]) else { return false }
        switch e.keyCode {
        case 53:
            if gestoLinea != nil { gestoLinea = nil } else { herramientaLineas = false }
        case 36, 76:
            if gestoLinea == nil { herramientaLineas = false }
        case 48:
            guard gestoLinea == nil, !vistaLineas.isEmpty else { return true }
            let atras = mods.contains(.shift)
            elegirLinea((lineaElegida ?? AgarreLinea(linea: 0, extremo: atras ? 0 : -1)).siguiente(entre: vistaLineas.count, atras: atras))
        case 51, 117:
            guard gestoLinea == nil, let a = lineaElegida else { return true }
            elegirLinea(nil)
            cambiarLineas(.quitar(a.linea), nombre: "Quitar una línea")
        case 123...126:
            guard let a = lineaElegida else { return false }
            let n = mods.contains(.shift) ? 10.0 : 1.0
            if gestoLinea == nil {
                empujarLinea(a, dx: e.keyCode == 123 ? -n : e.keyCode == 124 ? n : 0, dy: e.keyCode == 126 ? -n : e.keyCode == 125 ? n : 0)
            }
        default: return false
        }
        return true
    }

    /// Una flecha: un 0,1 % del lado largo. Mantenida, todo es el mismo arrastre, desde el documento de cuando se apretó.
    private func empujarLinea(_ a: AgarreLinea, dx: Double, dy: Double) {
        guard let img = editada, let i = info, let e = a.extremo else { return }
        if pulsacion == nil {
            guard vistaLineas.indices.contains(a.linea), let p = vistaLineas[a.linea][e], let r = revelado else { return }
            pulsacion = Pulsacion(id: Self.pasoLineas, antes: documento)
            sitioLinea = (r, p)
        }
        guard let (r, p) = sitioLinea else { return }
        let paso = VistaMascara.paso(dx: dx, dy: dy, en: CGSize(width: img.width, height: img.height))
        let hasta = CGPoint(x: p.x + paso.dx, y: p.y + paso.dy)
        do {
            previsualizar(.proceso2(try r.conLinea(.mover(a, a: hasta), ancho: i.width, alto: i.height)))
            sitioLinea = (r, hasta)
        } catch { aviso = "\(Self.pasoLineas): \(error)" }
        cerrarPulsacionSola()
    }

    struct GestoDeLinea {
        /// El extremo que se mueve o, al pulsar, la línea que hay debajo; ninguno, una nueva.
        var agarre: AgarreLinea?
        let desde: CGPoint
        var hasta: CGPoint
        var movido = false
    }
}

extension Darkroom {
    var capaLineas: LienzoVisor.CapaLineas? {
        guard m.manosLineas else { return nil }
        let m = self.m
        return LienzoVisor.CapaLineas(
            dibujo: .init(lineas: m.arrastrandoControl ? [] : m.lineasALaVista, elegida: m.lineaElegida, enMarcha: m.gestoLinea?.movido == true),
            toca: { m.agarreLinea(en: $0, lienzo: $1, tolerancia: $2) },
            empezar: { m.empezarLinea(en: $0, lienzo: $1, tolerancia: $2) },
            mover: { m.moverLinea(a: $0, lienzo: $1, escala: $2) },
            terminar: { m.terminarLinea() })
    }
}

extension LienzoVisor {
    struct CapaLineas {
        struct Dibujo: Equatable {
            var lineas: [LineaPerspectiva]
            var elegida: AgarreLinea?
            /// Con una línea en la mano: se alarga hasta los bordes, para alinearla con lo que marca.
            var enMarcha: Bool
        }
        var dibujo: Dibujo
        /// Lo que hay en un punto: el punto, el tamaño del lienzo y la tolerancia (10 px de pantalla).
        var toca: (CGPoint, CGSize, CGFloat) -> AgarreLinea?
        var empezar: (CGPoint, CGSize, CGFloat) -> Void
        /// Arrastrar: el punto, el tamaño del lienzo y lo que mide en él un píxel de pantalla.
        var mover: (CGPoint, CGSize, CGFloat) -> Void
        var terminar: () -> Void
    }

    /// Cada línea, en blanco sobre negro, con un círculo en cada extremo; la elegida, del color de la marca, y con el aro el que mueven
    /// las flechas. Del mismo grosor a cualquier aumento.
    func dibujarLineas(_ d: CapaLineas.Dibujo, en ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1
        let en = { (p: CGPoint) in CGPoint(x: p.x * self.bounds.width, y: p.y * self.bounds.height) }
        func traza(_ color: NSColor, _ alfa: CGFloat, _ ancho: CGFloat, _ camino: () -> Void) {
            for (c, w) in [(NSColor.black.withAlphaComponent(0.55 * alfa), ancho + 2), (color.withAlphaComponent(alfa), ancho)] {
                ctx.setStrokeColor(c.cgColor)
                ctx.setLineWidth(w / a)
                camino()
                ctx.strokePath()
            }
        }
        // La que se dibuja es la última; la que se mueve, la elegida.
        let enMano = d.enMarcha ? d.elegida?.linea ?? d.lineas.count - 1 : nil
        for (i, l) in d.lineas.enumerated() {
            guard let p = l.a.map(en), let q = l.b.map(en) else { continue }
            let color = i == d.elegida?.linea || i == enMano ? NSColor(Tema.cedro) : .white
            let (dx, dy) = (q.x - p.x, q.y - p.y), largo = hypot(dx, dy)
            if i == enMano, largo > 0 {
                let k = 2 * (bounds.width + bounds.height) / largo
                traza(color, 0.45, 1) { ctx.addLines(between: [CGPoint(x: p.x - k * dx, y: p.y - k * dy), CGPoint(x: q.x + k * dx, y: q.y + k * dy)]) }
            }
            traza(color, 1, 1.8) { ctx.addLines(between: [p, q]) }
            for x in [p, q] { traza(color, 1, 1.5) { ctx.addEllipse(in: CGRect(x: x.x - 5 / a, y: x.y - 5 / a, width: 10 / a, height: 10 / a)) } }
        }
        if let g = d.elegida, let e = g.extremo, d.lineas.indices.contains(g.linea), let p = d.lineas[g.linea][e].map(en) { dibujarAro(en: p, ctx) }
    }

    /// La cruz, que dibuja; sobre un extremo, la mano.
    func cursorDeLineas(_ e: NSEvent) -> NSCursor? {
        guard let c = lineas else { return nil }
        let p = convert(e.locationInWindow, from: nil)
        if c.dibujo.enMarcha { return c.dibujo.elegida == nil ? .crosshair : .closedHand }
        return c.toca(p, bounds.size, 10 / (enclosingScrollView?.magnification ?? 1))?.extremo == nil ? .crosshair : .openHand
    }
}
