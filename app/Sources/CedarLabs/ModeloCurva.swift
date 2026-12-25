import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Lo que se ajusta arrastrando sobre la foto: el tono que hay debajo del puntero, hacia arriba más y hacia abajo menos.
enum AjusteEnFoto: Equatable {
    /// La curva de puntos (T080).
    case curva
    /// La mezcla de color: los deslizadores del color que hay debajo (T081).
    case color(ArrastreColor)

    var instrucciones: String {
        switch self {
        case .color(.tono): "Arrastra hacia arriba o hacia abajo para girar el tono de lo que hay debajo · Esc lo suelta"
        case .color(.saturacion): "Arrastra hacia arriba para dar color a lo que hay debajo, hacia abajo para quitárselo · Esc lo suelta"
        case .color(.luminancia): "Arrastra hacia arriba para aclarar el color que hay debajo, hacia abajo para oscurecerlo · Esc lo suelta"
        case .curva: "Arrastra hacia arriba para aclarar lo que hay debajo, hacia abajo para oscurecerlo · Esc lo suelta"
        }
    }
}

/// Los puntos con que se trabaja y el documento que dieron: una recta se guarda sin puntos, y el que se está moviendo tiene que seguir
/// ahí aunque pase por ella.
struct TrabajoCurva {
    let canal: CanalCurva
    let puntos: PuntosCurva
    let documento: Documento
}

/// Un arrastre en la gráfica: el documento y los puntos de que parte, el punto que se lleva y adónde va, sin topes.
struct GestoCurva {
    let anterior: Documento
    let base: DocumentoRevelado
    var puntos: PuntosCurva
    let indice: Int
    var sitio: PuntoCurva
}

/// Lo que lleva un arrastre sobre la foto: un punto de la curva, o los deslizadores de un color.
enum AgarreEnFoto { case punto(PuntosCurva, Int), color(ArrastreColor, ColorMedido) }

/// Un arrastre sobre la foto. Lo que hay debajo lo mide el motor aparte: hasta que llega, sólo se apunta cuánto se arrastró.
struct GestoEnFoto {
    let ajuste: AjusteEnFoto
    let anterior: Documento
    let base: DocumentoRevelado
    let numero: Int
    /// Los puntos de pantalla arrastrados hacia arriba.
    var subido = 0.0
    var movido = false
    var soltado = false
    var agarre: AgarreEnFoto?
}

/// La curva de puntos (T080, DT112). La cuenta y las órdenes son las de Lightcraft, en el motor; aquí, qué punto se coge, un paso de
/// deshacer por gesto y las flechas para afinar.
extension Modelo {
    static let seccionCurva = "curva", idCurva = "curva.punto"
    /// Cerca de un punto, en puntos de pantalla: ahí se coge ése en vez de poner otro (como en Lightcraft).
    static let radioPuntoCurva = 10.0

    var curvaALaVista: Bool { esRevelado && desplegadas.contains(Self.seccionCurva) }

    /// Los puntos del canal que se ve.
    var puntosCurva: PuntosCurva? {
        if let t = trabajoCurva, t.canal == canalCurva, t.documento == documento { return t.puntos }
        return vistaCurva?.canal(canalCurva).map { PuntosCurva($0.puntos) }
    }

    /// Lo que se dibuja, cada vez que cambia el documento o se abre la sección.
    func ponerVistaCurva() {
        let v = curvaALaVista ? try? revelado?.vistaCurva() : nil
        guard v != vistaCurva else { return }
        let antes = vistaCurva?.canal(canalCurva)?.puntos.count
        vistaCurva = v
        if let v, !v.ofrecidos.contains(canalCurva) { canalCurva = .general }
        // Deshacer, un preset u otra foto se llevaron los puntos: el elegido ya no es el que era.
        let mio = trabajoCurva.map { $0.canal == canalCurva && $0.documento == documento } ?? false
        if !mio {
            if trabajoCurva != nil { trabajoCurva = nil }
            if puntoCurva != nil, antes != v?.canal(canalCurva)?.puntos.count { soltarPuntoCurva() }
        }
    }

    func canalCurvaCambiado() {
        elegirPuntoCurva(nil)
        trabajoCurva = nil
        histogramaCurvaAlDia()
    }

    /// Al abrir o cerrar la sección.
    func curvaAbiertaOCerrada() {
        if !curvaALaVista {
            if ajusteEnFoto == .curva { ajusteEnFoto = nil }
            elegirPuntoCurva(nil)
        }
        ponerVistaCurva()
        histogramaCurvaAlDia()
    }

    // MARK: El histograma de lo que entra

    /// Lo que entra en la curva no depende de ella, sino de lo que va antes: mover sus puntos no lo vuelve a pedir. Se pide aparte y
    /// cuando la foto está quieta, para que ni la curva ni la vista lo esperen.
    func histogramaCurvaAlDia() {
        guard curvaALaVista, gestoCurva == nil, gestoEnFoto == nil, !arrastrandoControl, let r = revelado, let s = sesionMotor, let id = seleccion else { return }
        let canal = canalCurva
        let suelta = canal == .general ? try? r.conCurvaRecta() : try? [CanalCurva.rojo, .verde, .azul].reduce(r) { try $0.conCurvaRecta($1) }
        guard let suelta else { return }
        if let h = histogramaCurva, h.foto == id, h.canal == canal, h.documento == suelta { return }
        tareaHistogramaCurva?.cancel()
        tareaHistogramaCurva = Task {
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
            let v = await Task.detached(priority: .utility) { try? s.histogramaDeLaCurva(canal, en: suelta) }.value
            guard !Task.isCancelled, seleccion == id, let v else { return }
            histogramaCurva = HistogramaCurva(foto: id, canal: canal, documento: suelta, cuentas: v)
        }
    }

    // MARK: Los puntos

    private func soltarPuntoCurva() {
        puntoCurva = nil
        if let v = monitorCurva {
            NSEvent.removeMonitor(v)
            monitorCurva = nil
        }
    }

    func elegirPuntoCurva(_ i: Int?) {
        guard i != puntoCurva else { return }
        if pulsacion?.id == Self.idCurva { acabarPulsacion() }
        guard let i else { return soltarPuntoCurva() }
        elegirControl(nil)
        elegirAsa(nil)
        elegirAsaMascara(nil)
        elegirLinea(nil)
        puntoCurva = i
        if monitorCurva == nil {
            monitorCurva = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
                let suya = MainActor.assumeIsolated { self?.teclaCurva(e) ?? false }
                return suya ? nil : e
            }
        }
    }

    /// Pone unos puntos sobre el documento de que se partió: mientras dura el gesto sólo se ve; al acabar, es un paso.
    private func ponerPuntos(_ p: PuntosCurva, sobre base: DocumentoRevelado, desde anterior: Documento? = nil) {
        do {
            let d = Documento.proceso2(try base.conCurva(canalCurva, p))
            trabajoCurva = TrabajoCurva(canal: canalCurva, puntos: p, documento: d)
            if let anterior { confirmar(d, desde: anterior, nombre: canalCurva.paso) } else if d != documento { previsualizar(d, gesto: Self.idCurva) }
        } catch { aviso = "Curva: \(frase(error))" }
    }

    /// Pulsar en la gráfica: coge el punto de debajo o pone uno. El segundo clic de dos seguidos sobre uno que ya estaba lo quita.
    func empezarCurva(en p: PuntoCurva, lado: Double, clics: Int) {
        guard curvaALaVista, gestoEnFoto == nil, let r = revelado, var q = puntosCurva else { return }
        acabarPulsacion()
        let anterior = documento
        if let i = q.cerca(de: p, lado: lado, radio: Self.radioPuntoCurva) {
            if clics == 2, puntoRecienPuesto != i { return quitarPuntoCurva(i) }
            puntoRecienPuesto = nil
            elegirPuntoCurva(i)
            gestoCurva = GestoCurva(anterior: anterior, base: r, puntos: q, indice: i, sitio: q.puntos[i])
        } else if let i = q.poner(p) {
            puntoRecienPuesto = i
            elegirPuntoCurva(nil)
            gestoCurva = GestoCurva(anterior: anterior, base: r, puntos: q, indice: i, sitio: q.puntos[i])
            ponerPuntos(q, sobre: r)
            elegirPuntoCurva(i)
        }
    }

    /// Arrastrar: lo que se movió el ratón, en lados de la gráfica; con ⌥, la décima parte.
    func moverCurva(dx: Double, dy: Double, fino: Bool) {
        guard var g = gestoCurva else { return }
        let k = fino ? 0.1 : 1.0
        g.sitio = PuntoCurva(g.sitio.x + dx * k, g.sitio.y + dy * k)
        g.puntos.mover(g.indice, a: g.sitio)
        gestoCurva = g
        ponerPuntos(g.puntos, sobre: g.base)
    }

    func terminarCurva() {
        guard let g = gestoCurva else { return }
        gestoCurva = nil
        confirmar(documento, desde: g.anterior, nombre: canalCurva.paso)
        histogramaCurvaAlDia()
    }

    /// Un extremo no se quita: vuelve a su esquina.
    func quitarPuntoCurva(_ i: Int) {
        guard let r = revelado, var q = puntosCurva, q.puntos.indices.contains(i) else { return }
        acabarPulsacion()
        let extremo = q.esExtremo(i)
        q.quitar(i)
        elegirPuntoCurva(extremo ? i : nil)
        ponerPuntos(q, sobre: r, desde: documento)
    }

    /// Una tecla con un punto elegido; devuelve si era suya. Las flechas lo mueven 1/255 (⇧, diez), Tab pasa al siguiente, Supr lo
    /// quita y Esc lo suelta.
    func teclaCurva(_ e: NSEvent) -> Bool {
        let flecha = (123...126).contains(e.keyCode), mia = pulsacion?.id == Self.idCurva
        if e.type == .keyUp {
            guard mia, flecha else { return false }
            acabarPulsacion()
            return true
        }
        guard let i = puntoCurva, espacio == .darkroom, !hojaDelante, let w = e.window, w.attachedSheet == nil, !w.isSheet else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        // Mantener una flecha es un paso; cualquier otra tecla lo cierra antes de hacer lo suyo.
        if mia, !e.isARepeat { acabarPulsacion() }
        guard curvaALaVista, mostrarInspector, let q = puntosCurva, q.puntos.indices.contains(i) else {
            elegirPuntoCurva(nil)
            return false
        }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .control, .option]) else { return false }
        // Con el botón del ratón apretado manda el ratón.
        if gestoCurva != nil || gestoEnFoto != nil { return flecha || [48, 51, 53, 117].contains(e.keyCode) }
        switch e.keyCode {
        case 48:
            let n = q.puntos.count, otro = i + (mods.contains(.shift) ? -1 : 1)
            // Con el acceso total por teclado de macOS, tras el último Tab sigue por la ventana; si no, da la vuelta.
            if !q.puntos.indices.contains(otro), NSApp.isFullKeyboardAccessEnabled {
                elegirPuntoCurva(nil)
                return false
            }
            elegirPuntoCurva((otro + n) % n)
        case 51, 117: quitarPuntoCurva(i)
        case 53: elegirPuntoCurva(nil)
        case 123...126:
            let n = mods.contains(.shift) ? 10.0 : 1.0
            empujarPuntoCurva(i, dx: e.keyCode == 123 ? -n : e.keyCode == 124 ? n : 0, dy: e.keyCode == 125 ? -n : e.keyCode == 126 ? n : 0)
        default: return false
        }
        return true
    }

    private func empujarPuntoCurva(_ i: Int, dx: Double, dy: Double) {
        guard let r = revelado, var q = puntosCurva else { return }
        if pulsacion == nil { pulsacion = Pulsacion(id: Self.idCurva, antes: documento) }
        q.empujar(i, dx: dx, dy: dy)
        ponerPuntos(q, sobre: r)
        cerrarPulsacionSola()
    }

    // MARK: Las hechas, y quitarla

    func curvaHecha(_ h: CurvaHecha) {
        ordenCurva("Curva: \(h.nombre.lowercased())") { try $0.conCurvaHecha(h) }
    }

    /// El canal que se ve, recto; o los cuatro.
    func enderezarCurva(todas: Bool = false) {
        let canal = canalCurva
        ordenCurva(todas ? "Quitar la curva" : "Quitar la \(canal.paso.lowercased())") { try $0.conCurvaRecta(todas ? nil : canal) }
    }

    private func ordenCurva(_ nombre: String, _ f: (DocumentoRevelado) throws -> DocumentoRevelado) {
        acabarPulsacion()
        guard let r = revelado else { return }
        elegirPuntoCurva(nil)
        trabajoCurva = nil
        do { confirmar(.proceso2(try f(r)), desde: documento, nombre: nombre) } catch { aviso = "Curva: \(frase(error))" }
    }

    // MARK: Desde la foto

    /// Al coger o soltar la herramienta: las del visor se quitan unas a otras.
    func ajusteEnFotoCambiado() {
        gestoEnFoto = nil
        entradaCurva = nil
        (bandasEnFoto, notaEnFoto) = ([], nil)
        if ajusteEnFoto != nil {
            (cuentagotas, herramientaLineas, herramientaRecorte, herramientaRetocar) = (nil, false, false, false)
            dibujarMascara(nil)
            if verAntes { verAntes = false }
            if comparar { comparar = false }
        }
        manosAlDia()
    }

    /// Esc suelta la herramienta; devuelve si la tecla era suya. Con un punto elegido, el primer Esc suelta el punto.
    func teclaAjusteEnFoto(_ e: NSEvent) -> Bool {
        guard e.keyCode == 53, ajusteEnFoto != nil, puntoCurva == nil, controlElegido == nil, espacio == .darkroom, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil
        else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        ajusteEnFoto = nil
        return true
    }

    /// Lo que dice el visor con la herramienta en la mano: los deslizadores que se mueven, por qué no valió lo último o qué hacer.
    var letreroEnFoto: String? { ajusteEnFoto.map { letreroMezcla ?? notaEnFoto ?? $0.instrucciones } }

    /// Pulsar en la foto: qué hay ahí. Todavía no cambia nada.
    func empezarEnFoto(x: Double, y: Double) {
        guard let ajuste = ajusteEnFoto, let r = revelado, let s = sesionMotor else { return }
        let canal = canalCurva, puntos = puntosCurva, linea = vistaCurva?.canal(canal)?.linea
        if ajuste == .curva, puntos == nil || linea == nil { return }
        acabarPulsacion()
        elegirPuntoCurva(nil)
        notaEnFoto = nil
        numeroEnFoto += 1
        let g = GestoEnFoto(ajuste: ajuste, anterior: documento, base: r, numero: numeroEnFoto)
        gestoEnFoto = g
        Task {
            do {
                switch ajuste {
                case .curva:
                    let v = try await Task.detached(priority: .userInitiated) { try s.entradaDeLaCurva(canal, en: r, x: x, y: y) }.value
                    guard gestoEnFoto?.numero == g.numero else { return }
                    entradaCurva = v
                    if var q = puntos, let linea, let i = q.delTono(v) ?? q.poner(PuntoCurva(v, VistaCurva.valor(linea, en: v))) { gestoEnFoto?.agarre = .punto(q, i) }
                case .color(let que):
                    let c = try await Task.detached(priority: .userInitiated) { try s.color(en: r, x: x, y: y, arrastre: que) }.value
                    guard gestoEnFoto?.numero == g.numero else { return }
                    gestoEnFoto?.agarre = .color(que, c)
                    bandasEnFoto = c.bandas.map(\.id)
                }
                llevarTono()
                if gestoEnFoto?.soltado == true { terminarEnFoto() }
            } catch {
                guard gestoEnFoto?.numero == g.numero else { return }
                gestoEnFoto = nil
                // Un gris no tiene color que mover: se dice sobre la foto, y la herramienta sigue en la mano.
                if case .color = ajuste { notaEnFoto = Self.conMayuscula(frase(error)) } else { aviso = "Curva: \(frase(error))" }
            }
        }
    }

    /// Arrastrar: los puntos de pantalla hacia arriba, en la curva cada uno 1/255; con ⌥, la décima parte.
    func moverEnFoto(_ dy: Double, fino: Bool) {
        guard gestoEnFoto != nil else { return }
        gestoEnFoto?.subido += dy * (fino ? 0.1 : 1)
        // Un clic con pulso no cambia nada: hacen falta 3 px de pantalla.
        if abs(gestoEnFoto?.subido ?? 0) >= (fino ? 0.3 : 3) { gestoEnFoto?.movido = true }
        llevarTono()
    }

    private func llevarTono() {
        guard let g = gestoEnFoto, g.movido else { return }
        switch g.agarre {
        case .punto(var q, let i):
            q.mover(i, a: PuntoCurva(q.puntos[i].x, q.puntos[i].y + g.subido / 255))
            ponerPuntos(q, sobre: g.base)
            if puntoCurva != i { elegirPuntoCurva(i) }
        case .color(let que, let c): llevarColor(que, c, g)
        case nil: break
        }
    }

    func terminarEnFoto() {
        guard let g = gestoEnFoto else { return }
        guard g.agarre != nil || !g.movido else {
            // Se soltó antes de saber qué había debajo: acaba al saberlo.
            gestoEnFoto?.soltado = true
            return
        }
        gestoEnFoto = nil
        entradaCurva = nil
        bandasEnFoto = []
        if g.movido {
            let nombre = if case .color(let que) = g.ajuste { "\(que.nombre) desde la foto" } else { canalCurva.paso }
            confirmar(documento, desde: g.anterior, nombre: nombre)
        }
        histogramaCurvaAlDia()
    }
}

/// Lo que entra en la curva de un canal, y de qué documento (sin esa curva) es.
struct HistogramaCurva: Equatable {
    let foto: Foto.ID
    let canal: CanalCurva
    let documento: DocumentoRevelado
    let cuentas: [UInt32]
}

extension Darkroom {
    /// Lo que se ajusta arrastrando sobre la foto.
    var capaTono: LienzoVisor.CapaTono? {
        guard m.ajusteEnFoto != nil, m.esRevelado, !m.mostrandoAntes else { return nil }
        let m = self.m
        return .init(empezar: { m.empezarEnFoto(x: $0, y: $1) }, mover: { m.moverEnFoto($0, fino: $1) }, terminar: { m.terminarEnFoto() })
    }
}

extension LienzoVisor {
    struct CapaTono {
        /// Pulsar: el punto de la vista, de 0 a 1.
        var empezar: (Double, Double) -> Void
        /// Arrastrar: los puntos de pantalla hacia arriba desde el evento anterior, y si va con ⌥.
        var mover: (Double, Bool) -> Void
        var terminar: () -> Void
    }
}

// MARK: Vistas

/// La gráfica y lo que la acompaña, encima de los deslizadores de las zonas.
struct EditorCurva: View {
    @Bindable var m: Modelo
    /// Dónde está el puntero dentro de la gráfica, para leer la curva ahí.
    @Estado private var puntero: Double?

    var body: some View {
        if let v = m.vistaCurva, let c = v.canal(m.canalCurva), let p = m.puntosCurva {
            if v.ofrecidos.count > 1 {
                Picker("Canal", selection: $m.canalCurva) { ForEach(v.ofrecidos) { Text($0.nombre).tag($0) } }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .accessibilityLabel("Canal de la curva")
                    .help("La general mueve los tonos sin cambiar el color. Las de los colores actúan después, y tiñen: subir el azul en las sombras las enfría.")
            }
            GraficaCurva(dibujo: .init(linea: c.linea, zonas: v.zonas, puntos: p.puntos, elegido: m.puntoCurva, canal: m.canalCurva,
                                       histograma: m.histogramaCurva.flatMap { $0.foto == m.seleccion && $0.canal == m.canalCurva ? $0.cuentas : nil }, marca: m.entradaCurva),
                         empezar: { m.empezarCurva(en: $0, lado: $1, clics: $2) },
                         mover: { m.moverCurva(dx: $0, dy: $1, fino: $2) },
                         terminar: { m.terminarCurva() },
                         puntero: { puntero = $0 })
                .aspectRatio(1, contentMode: .fit)
                .frame(maxWidth: 340)
                .frame(maxWidth: .infinity)
                .help("Pulsa para poner un punto y arrástralo (⌥, más fino). Dos clics lo quitan. Con uno elegido, las flechas lo mueven (⇧, diez), Tab pasa al siguiente y Supr lo quita.")
            Text(lectura(c, p)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
            HStack {
                Toggle(isOn: Binding(get: { m.ajusteEnFoto == .curva }, set: { m.ajusteEnFoto = $0 ? .curva : nil })) {
                    Label("Desde la foto", systemImage: "hand.point.up.left")
                }
                .toggleStyle(.button)
                .help("Arrastra sobre la foto: hacia arriba aclara el tono que hay debajo, hacia abajo lo oscurece.")
                Spacer()
                Menu(v.hecha.flatMap(CurvaHecha.init(rawValue:))?.nombre ?? "A medida") {
                    ForEach(CurvaHecha.allCases, id: \.self) { h in
                        Toggle(h.nombre, isOn: Binding(get: { v.hecha == h.rawValue }, set: { _ in m.curvaHecha(h) }))
                    }
                    Divider()
                    Button("Quitar la \(m.canalCurva.paso.lowercased())") { m.enderezarCurva() }.disabled(c.linea.count == 2)
                    Button("Quitar las cuatro") { m.enderezarCurva(todas: true) }.disabled(v.canales.allSatisfy { $0.linea.count == 2 })
                }
                .fixedSize()
                .accessibilityLabel("Curvas hechas")
            }
        }
    }

    /// Los números del punto elegido, o de la curva donde está el puntero.
    private func lectura(_ c: VistaCurva.Canal, _ p: PuntosCurva) -> String {
        let n = { (v: Double) in "\(Int((v * 255).rounded()))" }
        if let i = m.puntoCurva, p.puntos.indices.contains(i) { return "Entra \(n(p.puntos[i].x)) · sale \(n(p.puntos[i].y))" }
        if let x = m.entradaCurva ?? puntero { return "Entra \(n(x)) · sale \(n(VistaCurva.valor(c.linea, en: x)))" }
        return "De 0 (negro) a 255 (blanco)"
    }
}

struct GraficaCurva: NSViewRepresentable {
    var dibujo: LienzoCurva.Dibujo
    var empezar: (PuntoCurva, Double, Int) -> Void
    var mover: (Double, Double, Bool) -> Void
    var terminar: () -> Void
    var puntero: (Double?) -> Void

    func makeNSView(context: Context) -> LienzoCurva { LienzoCurva() }
    func updateNSView(_ v: LienzoCurva, context: Context) {
        (v.empezar, v.mover, v.terminar, v.puntero) = (empezar, mover, terminar, puntero)
        v.dibujo = dibujo
    }
}

/// El cuadro de la curva: lo que entra, de izquierda a derecha; lo que sale, de abajo arriba.
final class LienzoCurva: NSView {
    struct Dibujo: Equatable {
        var linea: [PuntoCurva] = []
        var zonas: [PuntoCurva]?
        var puntos: [PuntoCurva] = []
        var elegido: Int?
        var canal = CanalCurva.general
        var histograma: [UInt32]?
        /// Por dónde entra lo que se está pulsando en la foto.
        var marca: Double?
    }
    var dibujo = Dibujo() {
        didSet {
            guard dibujo != oldValue else { return }
            needsDisplay = true
            let p = dibujo.elegido.flatMap { dibujo.puntos.indices.contains($0) ? dibujo.puntos[$0] : nil }
            setAccessibilityValue(p.map { "punto \(dibujo.elegido! + 1) de \(dibujo.puntos.count): entra \(Int(($0.x * 255).rounded())), sale \(Int(($0.y * 255).rounded()))" }
                                  ?? "\(dibujo.puntos.count) puntos")
        }
    }
    var empezar: (PuntoCurva, Double, Int) -> Void = { _, _, _ in }
    var mover: (Double, Double, Bool) -> Void = { _, _, _ in }
    var terminar: () -> Void = {}
    var puntero: (Double?) -> Void = { _ in }
    private var ultimo: CGPoint?

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("Curva de tonos")
    }
    required init?(coder: NSCoder) { fatalError() }

    /// Sitio para que el punto de una esquina se vea y se coja entero.
    static let margen: CGFloat = 7
    var cuadro: CGRect { bounds.insetBy(dx: Self.margen, dy: Self.margen) }
    /// Dónde se dibuja un punto de la curva.
    func sitio(_ p: PuntoCurva) -> CGPoint {
        let c = cuadro
        return CGPoint(x: c.minX + p.x * c.width, y: c.minY + p.y * c.height)
    }
    private func punto(_ p: CGPoint) -> PuntoCurva {
        let c = cuadro
        return PuntoCurva(Double((p.x - c.minX) / max(c.width, 1)), Double((p.y - c.minY) / max(c.height, 1)))
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .crosshair) }

    override func mouseDown(with e: NSEvent) {
        let p = convert(e.locationInWindow, from: nil)
        ultimo = p
        empezar(punto(p), Double(cuadro.width), e.clickCount)
    }
    override func mouseDragged(with e: NSEvent) {
        guard let u = ultimo else { return }
        let p = convert(e.locationInWindow, from: nil), c = cuadro
        ultimo = p
        mover(Double((p.x - u.x) / max(c.width, 1)), Double((p.y - u.y) / max(c.height, 1)), e.modifierFlags.contains(.option))
    }
    override func mouseUp(with e: NSEvent) {
        ultimo = nil
        terminar()
    }

    override func updateTrackingAreas() {
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow], owner: self))
        super.updateTrackingAreas()
    }
    override func mouseMoved(with e: NSEvent) {
        let x = punto(convert(e.locationInWindow, from: nil)).x
        puntero(min(max(x, 0), 1))
    }
    override func mouseExited(with e: NSEvent) { puntero(nil) }

    static func color(_ c: CanalCurva) -> NSColor {
        switch c {
        case .general: NSColor(white: 0.95, alpha: 1)
        case .rojo: NSColor(srgbRed: 1, green: 0.42, blue: 0.38, alpha: 1)
        case .verde: NSColor(srgbRed: 0.42, green: 0.85, blue: 0.45, alpha: 1)
        case .azul: NSColor(srgbRed: 0.45, green: 0.66, blue: 1, alpha: 1)
        }
    }

    override func draw(_ sucio: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        let c = cuadro, color = Self.color(dibujo.canal)
        ctx.setFillColor(NSColor(white: 0.1, alpha: 1).cgColor)
        ctx.fill(c)
        func linea(_ p: [CGPoint], _ color: NSColor, _ ancho: CGFloat, _ trazos: [CGFloat] = []) {
            guard p.count > 1 else { return }
            ctx.setStrokeColor(color.cgColor)
            ctx.setLineWidth(ancho)
            ctx.setLineDash(phase: 0, lengths: trazos)
            ctx.addLines(between: p)
            ctx.strokePath()
        }
        if let h = dibujo.histograma, h.count == 256 {
            // Los dos niveles de los extremos se salen por arriba si la foto está recortada: la escala, por los de en medio.
            let v = h.map { Double($0).squareRoot() }, tope = max(v.dropFirst().dropLast().max() ?? 1, 1)
            ctx.move(to: CGPoint(x: c.minX, y: c.minY))
            for (i, a) in v.enumerated() { ctx.addLine(to: CGPoint(x: c.minX + c.width * CGFloat(i) / 255, y: c.minY + c.height * min(a / tope, 1) * 0.9)) }
            ctx.addLine(to: CGPoint(x: c.maxX, y: c.minY))
            ctx.closePath()
            ctx.setFillColor(color.withAlphaComponent(0.18).cgColor)
            ctx.fillPath()
        }
        for k in 1...3 {
            let q = Double(k) / 4
            linea([sitio(PuntoCurva(q, 0)), sitio(PuntoCurva(q, 1))], NSColor(white: 1, alpha: 0.12), 0.5)
            linea([sitio(PuntoCurva(0, q)), sitio(PuntoCurva(1, q))], NSColor(white: 1, alpha: 0.12), 0.5)
        }
        linea([sitio(PuntoCurva(0, 0)), sitio(PuntoCurva(1, 1))], NSColor(white: 1, alpha: 0.22), 0.5)
        if let z = dibujo.zonas { linea(z.map(sitio), NSColor(white: 1, alpha: 0.45), 1, [3, 3]) }
        if let x = dibujo.marca { linea([sitio(PuntoCurva(x, 0)), sitio(PuntoCurva(x, 1))], NSColor(white: 1, alpha: 0.6), 1) }
        linea(dibujo.linea.map(sitio), color, 1.6)
        ctx.setLineDash(phase: 0, lengths: [])
        for (i, p) in dibujo.puntos.enumerated() {
            let q = sitio(p), elegido = i == dibujo.elegido, r: CGFloat = elegido ? 5 : 3.5
            let o = CGRect(x: q.x - r, y: q.y - r, width: 2 * r, height: 2 * r)
            ctx.setFillColor((elegido ? NSColor(srgbRed: 0x92 / 255, green: 0x55 / 255, blue: 0x2F / 255, alpha: 1) : NSColor(white: 0.1, alpha: 1)).cgColor)
            ctx.fillEllipse(in: o)
            ctx.setStrokeColor(color.cgColor)
            ctx.setLineWidth(1.5)
            ctx.strokeEllipse(in: o)
        }
    }
}
