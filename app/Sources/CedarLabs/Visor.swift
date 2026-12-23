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
    var peticionZoom: (Modelo.Zoom, Int)
    var alCambiarAumento: (CGFloat) -> Void
    /// El tamaño del lienzo del visor en píxeles físicos, cada vez que cambia (T038: los borradores de un arrastre no pasan
    /// de él, como en Lightcraft).
    var alCambiarLienzo: (CGSize) -> Void = { _ in }
    /// Con el cuentagotas activo (D7), un clic en la imagen le pasa el punto, de 0 a 1 desde arriba a la izquierda.
    var cuentagotas: ((Double, Double) -> Void)? = nil
    /// Con la herramienta de recorte abierta (I13.5, G3): lo que se dibuja encima y a quién van los gestos.
    var recorte: LienzoVisor.CapaRecorte? = nil
    /// Con la de retocar (0.5, DT085), igual.
    var retoque: LienzoVisor.CapaRetoque? = nil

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
        context.coordinator.alCambiarAumento = alCambiarAumento
        if let s = sv as? ScrollVisor {
            s.alCambiarLienzo = alCambiarLienzo
            s.avisarLienzo()
        }
        let escala = sv.window?.backingScaleFactor ?? 2
        let tam = CGSize(width: max(pixeles.width, 1) / escala, height: max(pixeles.height, 1) / escala)
        if doc.frame.size != tam { doc.setFrameSize(tam) }
        doc.actualizar(editada: editada, original: original, comparar: comparar, division: division) { division = $0 }
        doc.cuentagotas = cuentagotas
        doc.recorte = recorte
        doc.retoque = retoque
        if peticionZoom.1 != context.coordinator.ultimaPeticion, editada != nil {
            context.coordinator.ultimaPeticion = peticionZoom.1
            let cb = alCambiarAumento, zoom = peticionZoom.0
            DispatchQueue.main.async { (sv as? ScrollVisor)?.aplicar(zoom, avisando: cb) }
        }
    }
}

/// El `NSScrollView` del visor, que avisa del tamaño de su lienzo en píxeles físicos al cambiar de tamaño, de pantalla o de
/// ventana (T038).
final class ScrollVisor: NSScrollView {
    var alCambiarLienzo: (CGSize) -> Void = { _ in }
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
        case .ajustar: magnify(toFit: doc.bounds)
        case .cien: setMagnification(1, centeredAt: NSPoint(x: doc.bounds.midX, y: doc.bounds.midY))
        }
        cb(magnification)
    }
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
    override func setFrameSize(_ nuevo: NSSize) {
        super.setFrameSize(nuevo)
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

    override var isFlipped: Bool { true }
    override var wantsUpdateLayer: Bool { true }
    /// Los gestos son del lienzo.
    override func hitTest(_ p: NSPoint) -> NSView? { nil }

    func poner(_ img: CGImage?, parte p: CGFloat = 1, en marco: CGRect) {
        if frame != marco { frame = marco }
        if img !== imagen || p != parte {
            imagen = img
            parte = p
            needsDisplay = true
        }
        ajustarFiltro()
    }
    override func updateLayer() {
        guard let l = layer else { return }
        l.contents = imagen.map { SuperficieVista.de($0) ?? $0 as Any }
        l.contentsGravity = .resize
        l.contentsRect = CGRect(x: 0, y: 0, width: parte, height: 1)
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
        }
        var dibujo: Dibujo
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
            }
        }
    }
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
    private var editada: CGImage?
    private var original: CGImage?
    private var comparar = false
    private var division = 0.5
    private var alMover: ((Double) -> Void)?
    var cuentagotas: ((Double, Double) -> Void)? {
        didSet { if (oldValue == nil) != (cuentagotas == nil) { window?.invalidateCursorRects(for: self) } }
    }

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
        let x = bounds.width * division
        let enseña = comparar && original != nil && x > 0
        fotoOriginal.isHidden = !enseña
        fotoOriginal.poner(enseña ? original : nil, parte: enseña ? division : 1,
                           en: enseña ? CGRect(x: 0, y: 0, width: x, height: bounds.height) : bounds)
        if encima.frame != bounds { encima.frame = bounds }
        repintarEncima()
    }
    /// Sin nada que dibujar, la capa de encima no existe para la GPU (al tamaño del lienzo pesa como la foto).
    private func repintarEncima() {
        encima.isHidden = recorte == nil && retoque == nil && !(comparar && original != nil)
        if !encima.isHidden { encima.needsDisplay = true }
    }

    func actualizar(editada: CGImage?, original: CGImage?, comparar: Bool, division: Double,
                    alMover: @escaping (Double) -> Void) {
        let cambia = editada !== self.editada || original !== self.original || comparar != self.comparar
            || division != self.division
        self.editada = editada
        self.original = original
        self.comparar = comparar
        self.division = division
        self.alMover = alMover
        if cambia { colocar() }
        window?.invalidateCursorRects(for: self)
    }

    private func dibujarEncima(_ ctx: CGContext) {
        if let r = recorte { dibujarRecorte(r.dibujo, en: ctx) }
        if let r = retoque { dibujarRetoque(r.dibujo, en: ctx) }
        guard comparar, original != nil else { return }
        let x = bounds.width * division
        // La línea y el asa, del mismo grosor en pantalla a cualquier aumento.
        let a = (enclosingScrollView?.magnification ?? 1)
        ctx.setStrokeColor(NSColor.white.withAlphaComponent(0.9).cgColor)
        ctx.setLineWidth(1.5 / a)
        ctx.strokeLineSegments(between: [CGPoint(x: x, y: 0), CGPoint(x: x, y: bounds.height)])
        let r = 9 / a
        let visible = visibleRect
        let cy = visible.midY
        ctx.setFillColor(NSColor.white.cgColor)
        ctx.fillEllipse(in: CGRect(x: x - r, y: cy - r, width: 2 * r, height: 2 * r))
        let etiqueta = [NSAttributedString.Key.font: NSFont.systemFont(ofSize: 11 / a, weight: .medium),
                        .foregroundColor: NSColor.white]
        ("Antes" as NSString).draw(at: CGPoint(x: x - 46 / a, y: visible.minY + 8 / a), withAttributes: etiqueta)
        ("Después" as NSString).draw(at: CGPoint(x: x + 8 / a, y: visible.minY + 8 / a), withAttributes: etiqueta)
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
        // Las asas: una cruz de 12 × 3 px en las esquinas y de 9 × 3 en los lados, del mismo tamaño a cualquier aumento.
        ctx.setFillColor(NSColor.white.cgColor)
        for (i, h) in d.vista.asas(en: bounds.size).enumerated() {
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
    }

    override func resetCursorRects() {
        if cuentagotas != nil || recorte?.dibujo.enderezando == true {
            addCursorRect(visibleRect, cursor: .crosshair)
            return
        }
        if let r = retoque {
            addCursorRect(visibleRect, cursor: cursorRetoque(r.dibujo.radio))
            return
        }
        guard comparar else { return }
        let x = bounds.width * division
        let a = enclosingScrollView?.magnification ?? 1
        addCursorRect(NSRect(x: x - 8 / a, y: 0, width: 16 / a, height: bounds.height), cursor: .resizeLeftRight)
    }

    /// Con el cuentagotas armado, el primer clic en la ventana ya elige aunque no sea la activa: si no, AppKit lo gasta en
    /// activarla y el clic se pierde (medido el 18-dic con el guion: app inactiva, el lienzo no recibía el clic).
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        cuentagotas != nil || recorte != nil || retoque != nil || super.acceptsFirstMouse(for: event)
    }

    override func mouseDown(with e: NSEvent) {
        if let c = cuentagotas, bounds.width > 0, bounds.height > 0 {
            // El lienzo va con y hacia abajo, como la imagen: el punto sale ya desde arriba a la izquierda.
            let p = convert(e.locationInWindow, from: nil)
            c(min(max(Double(p.x / bounds.width), 0), 1), min(max(Double(p.y / bounds.height), 0), 1))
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
        mover(e)
    }
    /// Dónde cae un evento en la vista, de 0 a 1.
    private func enVista(_ e: NSEvent) -> CGPoint? {
        guard bounds.width > 0, bounds.height > 0 else { return nil }
        let p = convert(e.locationInWindow, from: nil)
        return CGPoint(x: min(max(p.x / bounds.width, 0), 1), y: min(max(p.y / bounds.height, 0), 1))
    }
    override func mouseDragged(with e: NSEvent) {
        if let r = recorte {
            r.mover(convert(e.locationInWindow, from: nil), bounds.size, e.modifierFlags.contains(.shift))
            return
        }
        if let r = retoque {
            if let p = enVista(e) { r.mover(p, bounds.size) }
            return
        }
        mover(e)
    }
    override func mouseUp(with e: NSEvent) {
        recorte?.terminar()
        retoque?.terminar(bounds.size)
    }
    private func mover(_ e: NSEvent) {
        guard comparar, bounds.width > 0 else { return }
        let p = convert(e.locationInWindow, from: nil)
        alMover?(min(max(Double(p.x / bounds.width), 0), 1))
    }
}
