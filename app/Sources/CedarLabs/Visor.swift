import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// El visor: un `NSScrollView` con aumento (pellizco del trackpad), desplazamiento y centrado (DT010). El documento mide
/// la imagen en píxeles ÷ la escala de la pantalla, así que aumento 1 es el 100 %: un píxel de la imagen por píxel de
/// pantalla. La comparación son dos imágenes en el mismo documento: el zoom y el desplazamiento van juntos por construcción.
struct Visor: NSViewRepresentable {
    var editada: CGImage?
    var original: CGImage?
    var pixeles: CGSize
    var comparar: Bool
    @Binding var division: Double
    /// El «antes» encima y el «después» debajo, en vez de a los lados (T088).
    var apilado = false
    var peticionZoom: (Modelo.Zoom, Int)
    var alCambiarAumento: (CGFloat) -> Void
    /// El tamaño del lienzo del visor en píxeles físicos, cada vez que cambia (T038: los borradores de un arrastre no pasan
    /// de él, como en Lightcraft).
    var alCambiarLienzo: (CGSize) -> Void = { _ in }
    /// Con el cuentagotas activo (D7), un clic en la imagen le pasa el punto, de 0 a 1 desde arriba a la izquierda.
    var cuentagotas: ((Double, Double) -> Void)? = nil
    /// Lo que mide el cuentagotas, en píxeles de la foto: el cuadro que sigue al puntero (T095).
    var ladoCuentagotas: Int? = nil
    var guia: LienzoVisor.Guia? = nil
    /// Con la herramienta de recorte abierta (I13.5, G3): lo que se dibuja encima y a quién van los gestos.
    var recorte: LienzoVisor.CapaRecorte? = nil
    /// Con la de retocar (0.5, DT085), igual.
    var retoque: LienzoVisor.CapaRetoque? = nil
    /// Las máscaras que se cogen sobre la foto (T069, M3).
    var mascaras: LienzoVisor.CapaMascaras? = nil
    var lineas: LienzoVisor.CapaLineas? = nil
    /// Con la de ajustar el tono que hay debajo (T080).
    var tono: LienzoVisor.CapaTono? = nil
    /// Dónde está el puntero sobre la foto, de 0 a 1 desde arriba a la izquierda; `nil`, fuera (T086).
    var alPuntero: (CGPoint?) -> Void = { _ in }
    /// Al comparar dos fotos (T087), lo que une este visor con el otro, y si es el de la fija.
    var acople: AcopleVisores? = nil
    var esFijo = false
    /// Sólo la foto: el fondo, negro.
    var enNegro = false

    @MainActor final class Coordinador: NSObject {
        var ultimaPeticion = -1
        var alCambiarAumento: (CGFloat) -> Void = { _ in }
        @objc func aumentoTerminado(_ n: Notification) {
            if let sv = n.object as? NSScrollView { alCambiarAumento(sv.magnification) }
        }
    }
    func makeCoordinator() -> Coordinador { Coordinador() }

    func makeNSView(context: Context) -> NSScrollView {
        let sv = ScrollVisor()
        sv.contentView = ClipCentrado()
        sv.hasHorizontalScroller = true
        sv.hasVerticalScroller = true
        sv.scrollerStyle = .overlay
        sv.autohidesScrollers = true
        sv.allowsMagnification = true
        sv.minMagnification = 0.02
        sv.maxMagnification = 16
        sv.backgroundColor = Tema.fondoVisorNS
        sv.drawsBackground = true
        let doc = LienzoVisor()
        sv.documentView = doc
        NotificationCenter.default.addObserver(context.coordinator, selector: #selector(Coordinador.aumentoTerminado(_:)),
                                               name: NSScrollView.didEndLiveMagnifyNotification, object: sv)
        return sv
    }

    func updateNSView(_ sv: NSScrollView, context: Context) {
        guard let doc = sv.documentView as? LienzoVisor else { return }
        sv.backgroundColor = enNegro ? .black : Tema.fondoVisorNS
        context.coordinator.alCambiarAumento = alCambiarAumento
        if let s = sv as? ScrollVisor {
            s.alCambiarLienzo = alCambiarLienzo
            s.alCambiarAumento = alCambiarAumento
            s.avisarLienzo()
            s.acople = acople
            acople?.poner(s, fijo: esFijo)
            doc.mano = acople?.mano
            // Fuera de la actualización de la vista: el marco del navegador es estado de otra.
            if !esFijo, let mano = acople?.mano { DispatchQueue.main.async { [weak s] in if let s { mano.mirar(s) } } }
        }
        let escala = sv.window?.backingScaleFactor ?? 2
        let tam = CGSize(width: max(pixeles.width, 1) / escala, height: max(pixeles.height, 1) / escala)
        if doc.frame.size != tam {
            if let s = sv as? ScrollVisor { s.repartir { doc.setFrameSize(tam) } } else { doc.setFrameSize(tam) }
        }
        doc.actualizar(editada: editada, original: original, comparar: comparar, division: division, apilado: apilado) { division = $0 }
        doc.cuentagotas = cuentagotas
        doc.guia = guia
        doc.cuadro = cuentagotas == nil ? nil : ladoCuentagotas.map { CGFloat($0) / escala }
        doc.recorte = recorte
        doc.retoque = retoque
        doc.mascaras = mascaras
        doc.lineas = lineas
        doc.tono = tono
        doc.seguidor.avisar = { [weak doc, alPuntero] p in
            doc?.punteroMovido(p)
            alPuntero(p)
        }
        doc.alCambiarLaMano()
        if peticionZoom.1 != context.coordinator.ultimaPeticion, editada != nil {
            // Comparando, el visor que llega (el de otra foto) se queda donde se mira en vez de volver a la foto entera.
            let nuevo = context.coordinator.ultimaPeticion < 0
            context.coordinator.ultimaPeticion = peticionZoom.1
            if nuevo, let acople, acople.enlazado, let s = sv as? ScrollVisor {
                DispatchQueue.main.async { acople.colocar(s) }
                return
            }
            // Un escalón es desde lo que hay: el visor que llega no tiene de dónde, y de dos que van juntos lo da uno.
            let escalon = [.acercar, .alejar, .alternar].contains(peticionZoom.0)
            if escalon, esFijo, acople?.enlazado == true { return }
            let cb = alCambiarAumento, zoom = escalon && nuevo ? .ajustar : peticionZoom.0
            DispatchQueue.main.async { (sv as? ScrollVisor)?.aplicar(zoom, avisando: cb) }
        }
    }
}

/// El `NSScrollView` del visor, que avisa del tamaño de su lienzo en píxeles físicos al cambiar de tamaño, de pantalla o de
/// ventana (T038).
final class ScrollVisor: NSScrollView {
    /// Las barras, siempre flotantes (T102). Con un ratón conectado macOS pone las fijas, que aparecen al ampliar y le quitan 15 puntos a la
    /// foto: «entera» se medía con ellas puestas, y al comparar no se veía entera ninguna.
    override var scrollerStyle: NSScroller.Style {
        get { .overlay }
        set { super.scrollerStyle = .overlay }
    }
    var alCambiarLienzo: (CGSize) -> Void = { _ in }
    var alCambiarAumento: (CGFloat) -> Void = { _ in }
    /// El de la comparación (T087): al cambiar el sitio que hay, este visor sigue mirando donde miran los dos.
    var acople: AcopleVisores?
    /// Lo que cambia ahora es el sitio que hay, y no lo que mira quien lo usa.
    private(set) var repartiendo = false
    /// El aumento con el que la foto cabe entera; `nil` si el visor aún no tiene tamaño.
    var aumentoAjustado: CGFloat? {
        let h = contentView.frame.size
        guard let d = documentView?.frame.size, h.width > 0, h.height > 0, d.width > 0, d.height > 0 else { return nil }
        return min(h.width / d.width, h.height / d.height)
    }
    func repartir(_ cambio: () -> Void) {
        let antes = repartiendo
        repartiendo = true
        cambio()
        repartiendo = antes
        if !antes { acople?.colocar(self) }
    }
    private var ultimo: CGSize?
    private var zoomPendiente: (Modelo.Zoom, (CGFloat) -> Void)?

    /// Aplica el zoom pedido, o lo deja para cuando el visor tenga tamaño: al cambiar de foto SwiftUI lo monta de nuevo y lo
    /// coloca en una pasada posterior, y ajustar a un visor que mide cero deja el aumento en su mínimo: la foto, un punto en el
    /// centro (22-dic, una de tres corridas del guion).
    func aplicar(_ zoom: Modelo.Zoom, avisando cb: @escaping (CGFloat) -> Void) {
        guard let doc = documentView else { return }
        guard contentView.frame.width > 0, contentView.frame.height > 0 else {
            zoomPendiente = (zoom, cb)
            return
        }
        zoomPendiente = nil
        switch zoom {
        // No `magnify(toFit:)`: redondea a enteros lo que se ve, y una foto pequeña sale estirada y sin caber (23-dic).
        case .ajustar:
            setMagnification(aumentoAjustado ?? 1, centeredAt: NSPoint(x: doc.bounds.midX, y: doc.bounds.midY))
        case .cien: setMagnification(1, centeredAt: NSPoint(x: doc.bounds.midX, y: doc.bounds.midY))
        case .acercar, .alejar:
            let v = documentVisibleRect
            switch PasosZoom.siguiente(desde: Double(magnification), acercando: zoom == .acercar, entera: Double(aumentoAjustado ?? 1)) {
            case let .aumento(a): setMagnification(CGFloat(a), centeredAt: NSPoint(x: v.midX, y: v.midY))
            case .entera: return aplicar(.ajustar, avisando: cb)
            case nil: break
            }
        case .alternar:
            let v = documentVisibleRect
            switch ClicZoom.destino(desde: Double(magnification), entera: Double(aumentoAjustado ?? 1)) {
            case let .aumento(a): setMagnification(CGFloat(a), centeredAt: NSPoint(x: v.midX, y: v.midY))
            case .entera: return aplicar(.ajustar, avisando: cb)
            case nil: break
            }
        }
        cb(magnification)
    }

    /// Un clic en `p`, en las medidas del documento (T092): acerca con ese punto donde está, o deja la foto entera.
    func clic(en p: CGPoint) {
        guard let d = documentView?.frame.size, let entera = aumentoAjustado else { return }
        let v = contentView.bounds, q = CGPoint(x: (p.x - v.minX) * magnification, y: (p.y - v.minY) * magnification)
        switch ClicZoom.destino(desde: Double(magnification), entera: Double(entera)) {
        case .entera: aplicar(.ajustar, avisando: alCambiarAumento)
        case let .aumento(x):
            magnification = min(max(CGFloat(x), minMagnification), maxMagnification)
            contentView.scroll(to: ClicZoom.origen(punto: p, en: q, documento: d, hueco: contentView.frame.size, aumento: magnification))
            reflectScrolledClipView(contentView)
            alCambiarAumento(magnification)
        case nil: break
        }
    }
    /// Si se ve más grande que entera.
    var ampliada: Bool { aumentoAjustado.map { magnification > $0 * (1 + 1e-3) } ?? false }
    /// Coloca el visor sus partes: si había un zoom esperando, ya hay a qué ajustarlo.
    override func tile() {
        super.tile()
        if let (zoom, cb) = zoomPendiente, contentView.frame.width > 0, contentView.frame.height > 0 {
            zoomPendiente = nil
            // Fuera de la colocación: el aumento vuelve a colocar las partes, y avisar cambia el modelo.
            DispatchQueue.main.async { [weak self] in self?.aplicar(zoom, avisando: cb) }
        }
    }

    func avisarLienzo() {
        let e = window?.backingScaleFactor ?? 2
        let px = CGSize(width: (frame.width * e).rounded(), height: (frame.height * e).rounded())
        guard px != ultimo else { return }
        ultimo = px
        alCambiarLienzo(px)
    }
    /// Una foto que se ve entera se sigue viendo entera cuando cambia el sitio que hay: la ventana, un panel, o la otra foto que se
    /// va al dejar de comparar (24-dic: con «ver entera» pedido aparte, a veces llegaba antes que el sitio y quedaba a la mitad).
    override func setFrameSize(_ nuevo: NSSize) {
        let entera = acople?.enlazado != true && aumentoAjustado.map { abs(magnification / $0 - 1) < 1e-3 } ?? false
        repartir { super.setFrameSize(nuevo) }
        if entera, let doc = documentView, let a = aumentoAjustado, abs(magnification / a - 1) > 1e-6 {
            setMagnification(a, centeredAt: NSPoint(x: doc.bounds.midX, y: doc.bounds.midY))
            // Fuera de la colocación: avisar cambia el modelo.
            DispatchQueue.main.async { [weak self] in if let self { alCambiarAumento(magnification) } }
        }
        avisarLienzo()
    }
    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        avisarLienzo()
    }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        avisarLienzo()
    }
}

/// Centra el documento cuando es más pequeño que la ventana.
final class ClipCentrado: NSClipView {
    /// Con la herramienta de recorte abierta, el fondo de alrededor de la foto también es suyo, como en Lightcraft: un asa que está
    /// en el borde se coge por los dos lados, y girar se puede desde fuera de la foto.
    override func hitTest(_ p: NSPoint) -> NSView? {
        let v = super.hitTest(p)
        if v === self, let l = documentView as? LienzoVisor, l.recorte != nil { return l }
        return v
    }
    override func constrainBoundsRect(_ propuesto: NSRect) -> NSRect {
        var r = super.constrainBoundsRect(propuesto)
        guard let d = documentView else { return r }
        if r.width > d.frame.width { r.origin.x = (d.frame.width - r.width) / 2 }
        if r.height > d.frame.height { r.origin.y = (d.frame.height - r.height) / 2 }
        return r
    }
}

/// Una imagen como contenido de su capa: la escala y el color los pone la GPU al componer la ventana. Dibujada con
/// CoreGraphics en `draw`, cada borrador de un arrastre se reescalaba y convertía de color en el hilo principal: el 30 % de
/// su tiempo durante A8 (T036, medido el 22-dic con `CEDAR_MUESTREO=1`).
final class FotoVisor: NSView {
    private(set) var imagen: CGImage?
    /// La parte de la imagen que se enseña, desde la izquierda (la comparación parte el original por la división).
    private var parte: CGFloat = 1
    /// La parte se cuenta desde arriba.
    private var apilada = false

    override var isFlipped: Bool { true }
    override var wantsUpdateLayer: Bool { true }
    /// Los gestos son del lienzo.
    override func hitTest(_ p: NSPoint) -> NSView? { nil }

    func poner(_ img: CGImage?, parte p: CGFloat = 1, apilada otra: Bool = false, en marco: CGRect) {
        if frame != marco { frame = marco }
        if img !== imagen || p != parte || otra != apilada {
            imagen = img
            (parte, apilada) = (p, otra)
            needsDisplay = true
        }
        ajustarFiltro()
    }
    override func updateLayer() {
        guard let l = layer else { return }
        l.contents = imagen.map { SuperficieVista.de($0) ?? $0 as Any }
        l.contentsGravity = .resize
        l.contentsRect = apilada ? CGRect(x: 0, y: 0, width: 1, height: parte) : CGRect(x: 0, y: 0, width: parte, height: 1)
        ajustarFiltro()
    }
    /// Lineal mientras se enseñe a la mitad o más; por debajo, con niveles (cada píxel de pantalla ya abarca más de dos de la
    /// imagen, y lineal se salta alguno).
    private func ajustarFiltro() {
        guard let l = layer, let img = imagen, img.width > 0, parte > 0 else { return }
        let e = (window?.backingScaleFactor ?? 2) * (enclosingScrollView?.magnification ?? 1)
        l.minificationFilter = frame.width * e / (CGFloat(img.width) * parte) < 0.5 ? .trilinear : .linear
        l.magnificationFilter = .linear
    }
}

/// Lo que va dibujado encima de la foto: la herramienta de recorte y la división de la comparación.
final class EncimaVisor: NSView {
    var pintar: ((CGContext) -> Void)?
    override var isFlipped: Bool { true }
    override func hitTest(_ p: NSPoint) -> NSView? { nil }
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
    }
    required init?(coder: NSCoder) { fatalError() }
    override func draw(_ dirty: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        pintar?(ctx)
    }
}

/// Enseña la imagen revelada y, en comparación, el original a la izquierda de la división, con su asa.
final class LienzoVisor: NSView {
    /// La herramienta de recorte sobre el lienzo (I13.5, G3, DT046), como la dibuja Lightcraft en su estilo por defecto
    /// (`crop_overlay`, `ui-egui/src/panels/detail/crop.rs`): fuera del recorte, oscurecido; el borde; la guía; las asas;
    /// y, al girar, la rejilla de 4 × 4. Los gestos van al modelo en coordenadas del lienzo.
    struct CapaRecorte {
        struct Dibujo: Equatable {
            var vista: VistaRecorte
            var guia: GuiaRecorte?
            var orientacion: Int
            var girando: Bool
            /// La herramienta de enderezar abierta (G4): cursor en cruz y la rejilla de 4 × 4, como al girar.
            var enderezando = false
            /// La línea de nivel que se dibuja, en coordenadas del lienzo.
            var linea: [CGPoint]? = nil
            /// Lo que se escribe junto al puntero mientras se arrastra (T030); con las flechas, junto al asa.
            var letrero: String? = nil
            /// El asa que mueven las flechas (8, el recorte entero).
            var asa: Int? = nil
        }
        var dibujo: Dibujo
        /// Lo que hace el gesto en marcha, si lo hay: el cursor no cambia hasta soltar.
        var haciendo: () -> PulsacionRecorte? = { nil }
        /// Pulsar: el punto, el tamaño del lienzo, la tolerancia de las asas (12 px de pantalla), cuántos clics y si va con ⌘.
        var empezar: (CGPoint, CGSize, CGFloat, Int, Bool) -> Void
        /// Arrastrar: el punto, el tamaño del lienzo y si va con ⇧.
        var mover: (CGPoint, CGSize, Bool) -> Void
        var terminar: () -> Void
    }
    var recorte: CapaRecorte? {
        didSet {
            if oldValue?.dibujo != recorte?.dibujo { repintarEncima() }
            if (oldValue == nil) != (recorte == nil) || oldValue?.dibujo.enderezando != recorte?.dibujo.enderezando {
                window?.invalidateCursorRects(for: self)
                updateTrackingAreas()
            }
        }
    }
    /// Dónde está el puntero mientras se arrastra con la herramienta de recorte: junto a él va el letrero.
    private(set) var punteroRecorte: CGPoint?
    /// Dónde está el puntero con el pincel en la mano: ahí va su círculo.
    private(set) var punteroPincel: CGPoint?
    /// La guía de composición sobre la foto, sin recortar (T095).
    struct Guia: Equatable {
        var guia: GuiaRecorte
        var orientacion: Int
    }
    var guia: Guia? { didSet { if guia != oldValue { repintarEncima() } } }
    /// El lado de lo que mide el cuentagotas, en puntos del lienzo: un cuadro donde está el puntero (T095).
    var cuadro: CGFloat? {
        didSet {
            guard cuadro != oldValue else { return }
            repintarEncima()
        }
    }
    /// Dónde está el puntero, de 0 a 1 en la foto: lo dice `seguidor`, que mira siempre.
    private(set) var punteroCuadro: CGPoint?
    func punteroMovido(_ p: CGPoint?) {
        // Con la mano prestada no se mide.
        let p = mano?.prestada.puesta == true ? nil : p
        guard p != punteroCuadro else { return }
        punteroCuadro = p
        if cuadro != nil { repintarEncima() }
    }
    private func seguirPincel(_ e: NSEvent?) {
        guard mascaras?.pincel != nil else { return }
        // Con la mano prestada no se pinta: el círculo del pincel se quita.
        let e = mano?.prestada.puesta == true ? nil : e
        punteroPincel = e.map { convert($0.locationInWindow, from: nil) }
        repintarEncima()
    }
    private var zonaPuntero: NSTrackingArea?
    /// La vista que tiene puesta esa zona.
    private weak var zonaDe: NSView?
    /// La herramienta de retocar (0.5, DT085): las motas propuestas, en amarillo; los retoques puestos, en blanco; y lo que se
    /// está pintando. Los puntos van de 0 a 1 en la vista, desde arriba a la izquierda, y los radios, en anchos suyos.
    struct CapaRetoque {
        struct Dibujo: Equatable {
            var propuestas: [Mota]
            var retoques: [Mota]
            var trazo: [CGPoint]
            var radio: Double
        }
        var dibujo: Dibujo
        /// Pulsar: el punto, el tamaño del lienzo, la tolerancia (6 px de pantalla) y si va con ⌥.
        var empezar: (CGPoint, CGSize, CGFloat, Bool) -> Void
        var mover: (CGPoint, CGSize) -> Void
        var terminar: (CGSize) -> Void
    }
    var retoque: CapaRetoque? {
        didSet {
            if oldValue?.dibujo != retoque?.dibujo { repintarEncima() }
            if (oldValue == nil) != (retoque == nil) || oldValue?.dibujo.radio != retoque?.dibujo.radio {
                window?.invalidateCursorRects(for: self)
            }
        }
    }
    /// Las líneas de la perspectiva guiada (T034): sus gestos van directos al modelo, como los de las máscaras.
    var lineas: CapaLineas? {
        didSet {
            if oldValue?.dibujo != lineas?.dibujo { repintarEncima() }
            if (oldValue == nil) != (lineas == nil) {
                updateTrackingAreas()
                window?.invalidateCursorRects(for: self)
            }
        }
    }
    var mascaras: CapaMascaras? {
        didSet {
            if oldValue?.dibujo != mascaras?.dibujo || oldValue?.pincel != mascaras?.pincel { repintarEncima() }
            if mascaras?.pincel == nil { punteroPincel = nil }
            if (oldValue == nil) != (mascaras == nil) || oldValue?.dibujo.dibujando != mascaras?.dibujo.dibujando {
                window?.invalidateCursorRects(for: self)
                updateTrackingAreas()
            }
        }
    }
    private var editada: CGImage?
    private var original: CGImage?
    private var comparar = false
    private var division = 0.5
    private var apilado = false
    private var alMover: ((Double) -> Void)?
    var cuentagotas: ((Double, Double) -> Void)? {
        didSet { if (oldValue == nil) != (cuentagotas == nil) { window?.invalidateCursorRects(for: self) } }
    }
    var tono: CapaTono? {
        didSet { if (oldValue == nil) != (tono == nil) { window?.invalidateCursorRects(for: self) } }
    }
    /// La altura del último evento de un arrastre de tono, en puntos de la ventana.
    private var alturaTono: CGFloat?

    let fotoEditada = FotoVisor(), fotoOriginal = FotoVisor()
    private let encima = EncimaVisor()

    override var isFlipped: Bool { true }
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
        encima.pintar = { [weak self] in self?.dibujarEncima($0) }
        for v in [fotoEditada, fotoOriginal, encima] as [NSView] { addSubview(v) }
        colocar()
    }
    required init?(coder: NSCoder) { fatalError() }

    override func setFrameSize(_ nuevo: NSSize) {
        super.setFrameSize(nuevo)
        colocar()
    }
    /// Pone cada capa en su sitio. Sin comparar, el original se suelta: retendría su imagen.
    private func colocar() {
        fotoEditada.poner(editada, en: bounds)
        let antes = apilado ? CGRect(x: 0, y: 0, width: bounds.width, height: bounds.height * division)
            : CGRect(x: 0, y: 0, width: bounds.width * division, height: bounds.height)
        let enseña = comparar && original != nil && division > 0
        fotoOriginal.isHidden = !enseña
        fotoOriginal.poner(enseña ? original : nil, parte: enseña ? division : 1, apilada: enseña && apilado, en: enseña ? antes : bounds)
        if encima.frame != bounds { encima.frame = bounds }
        repintarEncima()
    }
    /// Sin nada que dibujar, la capa de encima no existe para la GPU (al tamaño del lienzo pesa como la foto).
    private func repintarEncima() {
        encima.isHidden = recorte == nil && retoque == nil && mascaras == nil && lineas == nil && cuadro == nil && guia == nil && !(comparar && original != nil)
        if !encima.isHidden { encima.needsDisplay = true }
    }

    func actualizar(editada: CGImage?, original: CGImage?, comparar: Bool, division: Double, apilado: Bool,
                    alMover: @escaping (Double) -> Void) {
        let cambia = editada !== self.editada || original !== self.original || comparar != self.comparar
            || division != self.division || apilado != self.apilado
        self.editada = editada
        self.original = original
        self.comparar = comparar
        self.division = division
        self.apilado = apilado
        self.alMover = alMover
        if cambia { colocar() }
        window?.invalidateCursorRects(for: self)
    }

    private func dibujarEncima(_ ctx: CGContext) {
        if let g = guia { dibujarGuia(g, en: ctx) }
        if let r = recorte { dibujarRecorte(r.dibujo, en: ctx) }
        if let r = retoque { dibujarRetoque(r.dibujo, en: ctx) }
        if let c = mascaras { dibujarMascaras(c.dibujo, en: ctx) }
        if let c = mascaras?.pincel { dibujarPincel(c, en: ctx) }
        if let c = lineas { dibujarLineas(c.dibujo, en: ctx) }
        if let l = cuadro, let p = punteroCuadro { dibujarCuadro(l, en: CGPoint(x: p.x * bounds.width, y: p.y * bounds.height), ctx) }
        guard comparar, original != nil else { return }
        let x = bounds.width * division, y = bounds.height * division
        // La línea y el asa, del mismo grosor en pantalla a cualquier aumento.
        let a = (enclosingScrollView?.magnification ?? 1)
        ctx.setStrokeColor(NSColor.white.withAlphaComponent(0.9).cgColor)
        ctx.setLineWidth(1.5 / a)
        ctx.strokeLineSegments(between: apilado ? [CGPoint(x: 0, y: y), CGPoint(x: bounds.width, y: y)] : [CGPoint(x: x, y: 0), CGPoint(x: x, y: bounds.height)])
        let r = 9 / a
        let visible = visibleRect
        let asa = apilado ? CGPoint(x: visible.midX, y: y) : CGPoint(x: x, y: visible.midY)
        ctx.setFillColor(NSColor.white.cgColor)
        ctx.fillEllipse(in: CGRect(x: asa.x - r, y: asa.y - r, width: 2 * r, height: 2 * r))
        let etiqueta = [NSAttributedString.Key.font: NSFont.systemFont(ofSize: 11 / a, weight: .medium),
                        .foregroundColor: NSColor.white]
        let (antes, despues) = apilado
            // Dentro de la foto, también en una vertical, que deja sitio a los lados.
            ? (CGPoint(x: max(visible.minX, 0) + 8 / a, y: y - 22 / a), CGPoint(x: max(visible.minX, 0) + 8 / a, y: y + 6 / a))
            : (CGPoint(x: x - 46 / a, y: visible.minY + 8 / a), CGPoint(x: x + 8 / a, y: visible.minY + 8 / a))
        ("Antes" as NSString).draw(at: antes, withAttributes: etiqueta)
        ("Después" as NSString).draw(at: despues, withAttributes: etiqueta)
    }

    /// Blanca sobre otra negra más ancha: se ve en lo claro y en lo oscuro, del mismo grosor a cualquier aumento.
    private func dibujarGuia(_ g: Guia, en ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1, t = bounds.size
        let trazos = ((try? g.guia.trazos(orientacion: g.orientacion, ancho: Double(t.width * a), alto: Double(t.height * a))) ?? []).filter { $0.count > 1 }
        for (color, ancho) in [(NSColor.black.withAlphaComponent(0.4), 2.4), (NSColor.white.withAlphaComponent(0.85), 0.8)] {
            ctx.setStrokeColor(color.cgColor)
            ctx.setLineWidth(ancho / a)
            for l in trazos {
                ctx.addLines(between: l.map { CGPoint(x: $0.x * t.width, y: $0.y * t.height) })
                ctx.strokePath()
            }
        }
    }

    /// Lo que se va a medir. De muy lejos es menos que un punto: se dibuja de 5, para que se vea dónde.
    private func dibujarCuadro(_ lado: CGFloat, en p: CGPoint, _ ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1, l = max(lado, 5 / a), r = CGRect(x: p.x - l / 2, y: p.y - l / 2, width: l, height: l)
        for (color, ancho) in [(NSColor.black.withAlphaComponent(0.5), 3.0), (NSColor.white, 1.2)] {
            ctx.setStrokeColor(color.cgColor)
            ctx.setLineWidth(ancho / a)
            ctx.stroke(r)
        }
    }

    private func dibujarRetoque(_ d: CapaRetoque.Dibujo, en ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1
        let camino = { (ps: [CGPoint]) -> CGPath in
            let c = CGMutablePath()
            c.addLines(between: ps.map { CGPoint(x: $0.x * self.bounds.width, y: $0.y * self.bounds.height) })
            // un punto solo no tiene contorno: un tramo de nada, con las puntas redondas, es un círculo
            if ps.count == 1, let p = ps.first { c.addLine(to: CGPoint(x: p.x * self.bounds.width + 0.01, y: p.y * self.bounds.height)) }
            return c
        }
        // El contorno de cada marca, 3 px de pantalla por fuera de lo que cubre: que se vea lo que hay dentro.
        for (lista, color, ancho) in [(d.retoques, NSColor.white.withAlphaComponent(0.75), 1.0), (d.propuestas, NSColor.systemYellow, 1.6)] {
            for m in lista {
                let r = max(m.radio_vista * bounds.width, 3 / a) + 3 / a
                let c = camino(m.vista.map { CGPoint(x: $0[0], y: $0[1]) })
                    .copy(strokingWithWidth: 2 * r, lineCap: .round, lineJoin: .round, miterLimit: 1).normalized(using: .winding)
                ctx.addPath(c)
                ctx.setStrokeColor(NSColor.black.withAlphaComponent(0.5).cgColor)
                ctx.setLineWidth((ancho + 1.4) / a)
                ctx.strokePath()
                ctx.addPath(c)
                ctx.setStrokeColor(color.cgColor)
                ctx.setLineWidth(ancho / a)
                ctx.strokePath()
            }
        }
        if !d.trazo.isEmpty {
            ctx.addPath(camino(d.trazo))
            ctx.setStrokeColor(NSColor.systemYellow.withAlphaComponent(0.45).cgColor)
            ctx.setLineWidth(2 * d.radio * bounds.width)
            ctx.setLineCap(.round)
            ctx.setLineJoin(.round)
            ctx.strokePath()
        }
    }

    /// El cursor de retocar: un círculo del tamaño de lo que se quita, de 8 a 128 puntos de pantalla.
    private func cursorRetoque(_ radio: Double) -> NSCursor {
        let d = min(max(2 * radio * bounds.width * (enclosingScrollView?.magnification ?? 1), 8), 128)
        let lado = d + 4
        let img = NSImage(size: NSSize(width: lado, height: lado), flipped: false) { r in
            let c = NSBezierPath(ovalIn: r.insetBy(dx: 2, dy: 2))
            NSColor.black.withAlphaComponent(0.6).setStroke()
            c.lineWidth = 2.5
            c.stroke()
            NSColor.white.setStroke()
            c.lineWidth = 1
            c.stroke()
            return true
        }
        return NSCursor(image: img, hotSpot: NSPoint(x: lado / 2, y: lado / 2))
    }

    private func dibujarRecorte(_ d: CapaRecorte.Dibujo, en ctx: CGContext) {
        let q = d.vista.esquinas(en: bounds.size)
        guard q.count == 4 else { return }
        let a = enclosingScrollView?.magnification ?? 1
        // Fuera del recorte, negro al 150/255; dentro, la foto tal cual.
        ctx.saveGState()
        ctx.addRect(bounds)
        ctx.addLines(between: q)
        ctx.closePath()
        ctx.setFillColor(NSColor.black.withAlphaComponent(150 / 255).cgColor)
        ctx.fillPath(using: .evenOdd)
        ctx.restoreGState()
        // (u, v) a lo ancho y a lo alto del recorte, girado con él.
        func en(_ u: CGFloat, _ v: CGFloat) -> CGPoint {
            CGPoint(x: q[0].x + (q[1].x - q[0].x) * u + (q[3].x - q[0].x) * v, y: q[0].y + (q[1].y - q[0].y) * u + (q[3].y - q[0].y) * v)
        }
        if d.girando || d.enderezando || d.linea != nil {
            ctx.setStrokeColor(NSColor.white.withAlphaComponent(200 / 255).cgColor)
            ctx.setLineWidth(1 / a)
            for t in [0.25, 0.5, 0.75] as [CGFloat] {
                ctx.strokeLineSegments(between: [en(t, 0), en(t, 1), en(0, t), en(1, t)])
            }
        }
        ctx.setStrokeColor(NSColor.white.cgColor)
        ctx.setLineWidth(1 / a)
        ctx.addLines(between: q)
        ctx.closePath()
        ctx.strokePath()
        // La guía, con el tamaño del recorte en pantalla (la espiral lo usa).
        if let g = d.guia {
            let cw = hypot(q[1].x - q[0].x, q[1].y - q[0].y) * a, ch = hypot(q[3].x - q[0].x, q[3].y - q[0].y) * a
            ctx.setStrokeColor(NSColor.white.withAlphaComponent(150 / 255).cgColor)
            ctx.setLineWidth(0.8 / a)
            for linea in (try? g.trazos(orientacion: d.orientacion, ancho: Double(cw), alto: Double(ch))) ?? [] where linea.count > 1 {
                ctx.addLines(between: linea.map { en($0.x, $0.y) })
                ctx.strokePath()
            }
        }
        // El asa de las flechas, con un aro del color de la marca sobre otro negro; el recorte entero, con su borde.
        let asas = d.vista.asas(en: bounds.size)
        if let i = d.asa {
            if asas.indices.contains(i) { dibujarAro(en: asas[i], ctx) } else {
                resaltar(ctx) {
                    ctx.addLines(between: q)
                    ctx.closePath()
                }
            }
        }
        // Las asas: una cruz de 12 × 3 px en las esquinas y de 9 × 3 en los lados, del mismo tamaño a cualquier aumento.
        ctx.setFillColor(NSColor.white.cgColor)
        for (i, h) in asas.enumerated() {
            let s = (i < 4 ? 12 : 9) / a, g = 3 / a
            ctx.fill(CGRect(x: h.x - s / 2, y: h.y - g / 2, width: s, height: g))
            ctx.fill(CGRect(x: h.x - g / 2, y: h.y - s / 2, width: g, height: s))
        }
        // La línea de nivel: blanca de 1,5 px sobre una negra de 3 px al 140/255, como la de Lightcraft.
        if let l = d.linea, l.count == 2 {
            for (color, ancho) in [(NSColor.black.withAlphaComponent(140 / 255), 3.0), (NSColor.white, 1.5)] {
                ctx.setStrokeColor(color.cgColor)
                ctx.setLineWidth(ancho / a)
                ctx.strokeLineSegments(between: l)
            }
        }
        if let t = d.letrero, let p = punteroRecorte ?? d.asa.flatMap({ asas.indices.contains($0) ? asas[$0] : nil }) { dibujarLetrero(t, en: p) }
    }

    /// El letrero, junto al puntero y dentro de lo que se ve, del mismo tamaño a cualquier aumento.
    private func dibujarLetrero(_ texto: String, en p: CGPoint) {
        let e = 1 / (enclosingScrollView?.magnification ?? 1)
        let s = NSAttributedString(string: texto, attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 12.5 * e, weight: .regular), .foregroundColor: NSColor.white])
        let t = s.size()
        let r = LetreroRecorte.sitio(p, tam: CGSize(width: t.width + 12 * e, height: t.height + 6 * e), en: visibleRect, escala: e)
        NSColor.black.withAlphaComponent(170 / 255).setFill()
        NSBezierPath(roundedRect: r, xRadius: 4 * e, yRadius: 4 * e).fill()
        s.draw(at: CGPoint(x: r.minX + 6 * e, y: r.minY + 3 * e))
    }

    let seguidor = SeguidorPuntero()

    /// Sigue al puntero desde que está en la ventana. AppKit no llama a `updateTrackingAreas` por una vista nueva, ni con la app delante
    /// (medido el 26-dic): sólo cuando algo más se mueve, y hasta entonces ni la lectura ni el cuentagotas oían nada (T106).
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil { seguidor.seguir(self) }
    }

    // MARK: el cursor de la herramienta de recorte (T030)

    /// Un recorte girado no es un rectángulo de los de `addCursorRect`: con la herramienta abierta, el cursor se pone según se
    /// mueve el puntero.
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        seguidor.seguir(self)
        if let z = zonaPuntero { zonaDe?.removeTrackingArea(z) }
        zonaPuntero = nil
        guard mascaras != nil || lineas != nil || recorte?.dibujo.enderezando == false else { return }
        let z = NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .cursorUpdate, .activeInKeyWindow, .inVisibleRect], owner: self)
        // Recortando, también en el fondo de alrededor de la foto, que es de la herramienta (`ClipCentrado.hitTest`).
        let donde: NSView = recorte != nil ? enclosingScrollView?.contentView ?? self : self
        donde.addTrackingArea(z)
        (zonaPuntero, zonaDe) = (z, donde)
    }
    override func mouseExited(with e: NSEvent) {
        super.mouseExited(with: e)
        seguirPincel(nil)
    }
    override func mouseMoved(with e: NSEvent) {
        super.mouseMoved(with: e)
        seguirPincel(e)
        (cursorPrestado ?? cursorDelRecorte(e) ?? cursorDeMascara(e) ?? cursorDeLineas(e))?.set()
    }
    override func cursorUpdate(with e: NSEvent) {
        if let c = cursorPrestado ?? cursorDelRecorte(e) ?? cursorDeMascara(e) ?? cursorDeLineas(e) { c.set() } else { super.cursorUpdate(with: e) }
    }
    /// El cursor en el punto de un evento; con ⌘ se dibuja una línea de nivel, y es la cruz.
    func cursorDelRecorte(_ e: NSEvent) -> NSCursor? {
        guard let r = recorte, !r.dibujo.enderezando, cuentagotas == nil else { return nil }
        let haciendo = r.haciendo()
        if haciendo == nil && e.modifierFlags.contains(.command) { return .crosshair }
        let c = r.dibujo.vista.cursor(en: convert(e.locationInWindow, from: nil), tam: bounds.size,
                                      tolerancia: 12 / (enclosingScrollView?.magnification ?? 1), haciendo: haciendo)
        return Self.cursor(c, agarrado: haciendo != nil)
    }
    static func cursor(_ c: CursorRecorte, agarrado: Bool = false) -> NSCursor {
        switch c {
        case .mover: agarrado ? .closedHand : .openHand
        case .estirar(.vertical): .frameResize(position: .top, directions: .all)
        case .estirar(.horizontal): .frameResize(position: .right, directions: .all)
        case .estirar(.noroesteSureste): .frameResize(position: .topLeft, directions: .all)
        case .estirar(.noresteSuroeste): .frameResize(position: .topRight, directions: .all)
        case let .girar(a): cursoresGirar[(Int((a * 180 / .pi / 5).rounded()) + 144) % 72]
        }
    }
    /// La flecha de girar, cada 5°: un arco con dos puntas, blanco con el filo negro. El 0 mira hacia arriba.
    private static let cursoresGirar: [NSCursor] = (0..<72).map { paso in
        let img = NSImage(size: NSSize(width: 26, height: 26), flipped: true) { _ in
            let t = NSAffineTransform()
            t.translateX(by: 13, yBy: 13)
            t.rotate(byDegrees: CGFloat(paso * 5))
            t.concat()
            // El arco, de 9 puntos de radio, con el centro por debajo del cursor; las puntas, hacia abajo y hacia fuera.
            let arco = NSBezierPath()
            arco.appendArc(withCenter: NSPoint(x: 0, y: 5), radius: 9, startAngle: 205, endAngle: 335)
            for lado in [-1.0, 1.0] {
                let p = NSPoint(x: lado * 9 * cos(25 * Double.pi / 180), y: 5 - 9 * sin(25 * Double.pi / 180))
                arco.move(to: NSPoint(x: p.x - lado * 4.6, y: p.y - 0.4))
                arco.line(to: p)
                arco.line(to: NSPoint(x: p.x + lado * 1.6, y: p.y - 4.4))
            }
            arco.lineCapStyle = .round
            arco.lineJoinStyle = .round
            for (color, ancho) in [(NSColor.black, 3.6), (NSColor.white, 1.6)] {
                color.setStroke()
                arco.lineWidth = ancho
                arco.stroke()
            }
            return true
        }
        return NSCursor(image: img, hotSpot: NSPoint(x: 13, y: 13))
    }

    // MARK: la mano (T092)

    var mano: ManoVisor?
    /// El ratón está apretado sobre la foto.
    private(set) var apretado = false
    /// Un clic o un arrastre que es de la mano y no de una herramienta: el punto de la foto que se cogió, y dónde.
    private var gestoMano: (agarre: CGPoint, inicio: NSPoint, movida: Bool)?
    /// Nada se lleva el clic en la foto.
    var sinHerramienta: Bool { cuentagotas == nil && tono == nil && recorte == nil && retoque == nil && mascaras == nil && lineas == nil }
    private var visor: ScrollVisor? { enclosingScrollView as? ScrollVisor }

    /// Se ha cerrado la herramienta: la mano ya no es prestada.
    func alCambiarLaMano() {
        if sinHerramienta, mano?.prestada.puesta == true, !apretado { mano?.soltar() }
    }

    /// A menos de 8 puntos de pantalla de la división del antes y el después.
    private func cogeLaDivision(_ e: NSEvent) -> Bool {
        guard comparar else { return false }
        let p = convert(e.locationInWindow, from: nil), a = enclosingScrollView?.magnification ?? 1
        return abs(apilado ? p.y - bounds.height * division : p.x - bounds.width * division) * a <= 8
    }

    private var cursorSuyo: NSCursor {
        if gestoMano?.movida == true { return .closedHand }
        return visor?.ampliada == true ? .openHand : .zoomIn
    }
    private var cursorPrestado: NSCursor? { mano?.prestada.puesta == true ? cursorSuyo : nil }

    /// La barra espaciadora ha bajado o ha subido.
    func cursorDeLaMano() {
        window?.invalidateCursorRects(for: self)
        guard let w = window, visibleRect.contains(convert(w.mouseLocationOutsideOfEventStream, from: nil)) else { return }
        seguirPincel(nil)
        punteroMovido(nil)
        cursorPrestado?.set()
    }

    /// Si el ratón es de la mano, lo coge.
    private func empezarMano(_ e: NSEvent) -> Bool {
        guard mano?.prestada.puesta == true || (sinHerramienta && !cogeLaDivision(e)) else { return false }
        mano?.usar()
        gestoMano = (convert(e.locationInWindow, from: nil), e.locationInWindow, false)
        return true
    }
    private func moverMano(_ e: NSEvent) {
        guard let g = gestoMano, let v = visor else { return }
        if !g.movida {
            guard hypot(e.locationInWindow.x - g.inicio.x, e.locationInWindow.y - g.inicio.y) >= 3 else { return }
            gestoMano?.movida = true
        }
        guard v.ampliada else { return }
        NSCursor.closedHand.set()
        // El punto que se cogió sigue bajo el puntero.
        let p = convert(e.locationInWindow, from: nil), o = v.contentView.bounds.origin
        v.contentView.scroll(to: v.contentView.constrainBoundsRect(NSRect(origin: CGPoint(x: o.x + g.agarre.x - p.x, y: o.y + g.agarre.y - p.y), size: v.contentView.bounds.size)).origin)
        v.reflectScrolledClipView(v.contentView)
    }
    private func terminarMano() {
        guard let g = gestoMano else { return }
        gestoMano = nil
        if !g.movida { visor?.clic(en: g.agarre) }
        window?.invalidateCursorRects(for: self)
        cursorSuyo.set()
    }

    override func resetCursorRects() {
        if let c = cursorPrestado {
            addCursorRect(visibleRect, cursor: c)
            return
        }
        if cuentagotas != nil || tono != nil || recorte?.dibujo.enderezando == true {
            addCursorRect(visibleRect, cursor: .crosshair)
            return
        }
        if recorte != nil { return }
        if let r = retoque {
            addCursorRect(visibleRect, cursor: cursorRetoque(r.dibujo.radio))
            return
        }
        // Con las máscaras, el cursor depende de lo que haya debajo: lo pone `mouseMoved`.
        guard mascaras == nil, lineas == nil else { return }
        guard comparar else { return addCursorRect(visibleRect, cursor: cursorSuyo) }
        // La división, y a los dos lados, la mano.
        let h = 8 / (enclosingScrollView?.magnification ?? 1), v = visibleRect
        let (tiras, quien): ([NSRect], NSCursor) = apilado
            ? { let y = bounds.height * division; return ([NSRect(x: v.minX, y: v.minY, width: v.width, height: y - h - v.minY), NSRect(x: v.minX, y: y - h, width: v.width, height: 2 * h), NSRect(x: v.minX, y: y + h, width: v.width, height: v.maxY - y - h)], .resizeUpDown) }()
            : { let x = bounds.width * division; return ([NSRect(x: v.minX, y: v.minY, width: x - h - v.minX, height: v.height), NSRect(x: x - h, y: v.minY, width: 2 * h, height: v.height), NSRect(x: x + h, y: v.minY, width: v.maxX - x - h, height: v.height)], .resizeLeftRight) }()
        for (i, r) in tiras.enumerated() where r.width > 0 && r.height > 0 { addCursorRect(r.intersection(v), cursor: i == 1 ? quien : cursorSuyo) }
    }

    /// Con el cuentagotas armado, el primer clic en la ventana ya elige aunque no sea la activa: si no, AppKit lo gasta en
    /// activarla y el clic se pierde (medido el 18-dic con el guion: app inactiva, el lienzo no recibía el clic).
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        cuentagotas != nil || tono != nil || recorte != nil || retoque != nil || mascaras != nil || lineas != nil || super.acceptsFirstMouse(for: event)
    }

    override func mouseDown(with e: NSEvent) {
        apretado = true
        if empezarMano(e) { return }
        if let c = cuentagotas, bounds.width > 0, bounds.height > 0 {
            // El lienzo va con y hacia abajo, como la imagen: el punto sale ya desde arriba a la izquierda.
            let p = convert(e.locationInWindow, from: nil)
            c(min(max(Double(p.x / bounds.width), 0), 1), min(max(Double(p.y / bounds.height), 0), 1))
            return
        }
        if let t = tono, let p = enVista(e) {
            alturaTono = e.locationInWindow.y
            t.empezar(p.x, p.y)
            return
        }
        if let r = recorte {
            r.empezar(convert(e.locationInWindow, from: nil), bounds.size, 12 / (enclosingScrollView?.magnification ?? 1), e.clickCount,
                      e.modifierFlags.contains(.command))
            return
        }
        if let r = retoque, let p = enVista(e) {
            r.empezar(p, bounds.size, 6 / (enclosingScrollView?.magnification ?? 1), e.modifierFlags.contains(.option))
            return
        }
        if let c = mascaras {
            seguirPincel(e)
            c.empezar(convert(e.locationInWindow, from: nil), bounds.size, 10 / (enclosingScrollView?.magnification ?? 1),
                      e.modifierFlags.contains(.option), e.modifierFlags.contains(.shift))
            cursorDeMascara(e)?.set()
            return
        }
        if let c = lineas {
            c.empezar(convert(e.locationInWindow, from: nil), bounds.size, 10 / (enclosingScrollView?.magnification ?? 1))
            return
        }
        mover(e)
    }
    /// Dónde cae un evento en la vista, de 0 a 1.
    private func enVista(_ e: NSEvent) -> CGPoint? {
        guard bounds.width > 0, bounds.height > 0 else { return nil }
        let p = convert(e.locationInWindow, from: nil)
        return CGPoint(x: min(max(p.x / bounds.width, 0), 1), y: min(max(p.y / bounds.height, 0), 1))
    }
    override func mouseDragged(with e: NSEvent) {
        if gestoMano != nil { return moverMano(e) }
        if let t = tono, let y = alturaTono {
            alturaTono = e.locationInWindow.y
            t.mover(Double(e.locationInWindow.y - y), e.modifierFlags.contains(.option))
            return
        }
        if let r = recorte {
            let p = convert(e.locationInWindow, from: nil)
            r.mover(p, bounds.size, e.modifierFlags.contains(.shift))
            punteroRecorte = p
            cursorDelRecorte(e)?.set()
            repintarEncima()
            return
        }
        if let r = retoque {
            if let p = enVista(e) { r.mover(p, bounds.size) }
            return
        }
        if let c = mascaras {
            seguirPincel(e)
            c.mover(convert(e.locationInWindow, from: nil), bounds.size, 1 / (enclosingScrollView?.magnification ?? 1),
                    e.modifierFlags.contains(.option), e.modifierFlags.contains(.shift))
            cursorDeMascara(e)?.set()
            return
        }
        if let c = lineas {
            c.mover(convert(e.locationInWindow, from: nil), bounds.size, 1 / (enclosingScrollView?.magnification ?? 1))
            cursorDeLineas(e)?.set()
            return
        }
        mover(e)
    }
    override func mouseUp(with e: NSEvent) {
        apretado = false
        if gestoMano != nil { return terminarMano() }
        if alturaTono != nil {
            alturaTono = nil
            tono?.terminar()
            return
        }
        if let r = recorte {
            r.terminar()
            punteroRecorte = nil
            cursorDelRecorte(e)?.set()
            repintarEncima()
        }
        retoque?.terminar(bounds.size)
        if let c = mascaras {
            c.terminar()
            cursorDeMascara(e)?.set()
        }
        if let c = lineas {
            c.terminar()
            cursorDeLineas(e)?.set()
        }
    }
    private func mover(_ e: NSEvent) {
        guard comparar, bounds.width > 0 else { return }
        let p = convert(e.locationInWindow, from: nil)
        alMover?(min(max(Double(apilado ? p.y / bounds.height : p.x / bounds.width), 0), 1))
    }
}

/// Dice dónde está el puntero sobre la foto, con cualquier herramienta o sin ninguna (T086). Con su propia zona y su propio dueño: la del
/// lienzo pone cursores, y sólo existe con las herramientas que los cambian.
@MainActor final class SeguidorPuntero: NSObject {
    var avisar: (CGPoint?) -> Void = { _ in }
    private weak var vista: NSView?
    private var zona: NSTrackingArea?

    func seguir(_ v: NSView) {
        guard zona == nil || vista !== v else { return }
        if let z = zona { vista?.removeTrackingArea(z) }
        let z = NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        v.addTrackingArea(z)
        (zona, vista) = (z, v)
    }

    @objc(mouseEntered:) func mouseEntered(with e: NSEvent) { mouseMoved(with: e) }
    @objc(mouseExited:) func mouseExited(with _: NSEvent) { avisar(nil) }
    @objc(mouseMoved:) func mouseMoved(with e: NSEvent) {
        guard let v = vista, v.bounds.width > 0, v.bounds.height > 0 else { return }
        let p = v.convert(e.locationInWindow, from: nil)
        avisar(v.bounds.contains(p) ? CGPoint(x: p.x / v.bounds.width, y: p.y / v.bounds.height) : nil)
    }
}
