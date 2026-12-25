import AppKit
import CedarKit

/// Dos visores que miran al mismo sitio (T087, DT118): lo que se mueve en uno se mueve en el otro. Suelto, no hace nada.
@MainActor final class AcopleVisores: NSObject {
    private(set) weak var fijo: ScrollVisor?
    private(set) weak var activo: ScrollVisor?
    /// Donde se mira en las dos; con él se coloca el visor que llega: el de la foto siguiente, o el que cambia de tamaño.
    private(set) var encuadre: EncuadreVisor?
    var enlazado: Bool { encuadre != nil }
    /// El aumento con el que ha quedado el de la foto activa, para que se revele al tamaño que toca.
    var alCambiarAumento: (CGFloat) -> Void = { _ in }
    private var colocando = false
    /// La mano prestada y el marco del navegador (T092).
    let mano = ManoVisor()

    func poner(_ v: ScrollVisor, fijo esFijo: Bool) {
        guard (esFijo ? fijo : activo) !== v else { return }
        if esFijo { fijo = v } else { activo = v }
        v.contentView.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(self, selector: #selector(seMovio(_:)), name: NSView.boundsDidChangeNotification, object: v.contentView)
    }

    /// Desde ahora van juntos, con lo que se ve en el de la activa.
    func enlazar() { encuadre = activo.flatMap(leer) ?? EncuadreVisor(centro: CGPoint(x: 0.5, y: 0.5), aumento: nil) }
    func soltar() { encuadre = nil }

    private func leer(_ v: ScrollVisor) -> EncuadreVisor? {
        guard let d = v.documentView?.frame.size, let a = v.aumentoAjustado, v.contentView.bounds.width > 0 else { return nil }
        return EncuadreVisor(visible: v.contentView.bounds, documento: d, aumento: v.magnification, ajustado: a)
    }

    @objc private func seMovio(_ n: Notification) {
        if let v = activo, v.contentView === n.object as? NSView { mano.mirar(v) }
        // Lo que mueve la propia ventana al repartir el sitio, o el otro visor al seguir a éste, no es un gesto.
        guard enlazado, !colocando, let v = [fijo, activo].compactMap({ $0 }).first(where: { $0.contentView === n.object as? NSView }), !v.repartiendo,
              let e = leer(v), e != encuadre, !esRedondeo(e, v) else { return }
        encuadre = e
        if let otro = v === fijo ? activo : fijo { colocar(otro) }
    }

    /// AppKit lleva lo colocado al píxel de pantalla más cercano y lo avisa después, ya fuera de `colocar`. Tomarlo por un gesto movía el sitio
    /// medio píxel cada vez que se pasaba de foto (T102).
    private func esRedondeo(_ e: EncuadreVisor, _ v: ScrollVisor) -> Bool {
        guard let antes = encuadre, e.aumento == antes.aumento, let d = v.documentView?.frame.size else { return false }
        let medioPixel = 0.5 / (v.window?.backingScaleFactor ?? 2) + 0.01
        return abs(e.centro.x - antes.centro.x) * d.width * v.magnification <= medioPixel && abs(e.centro.y - antes.centro.y) * d.height * v.magnification <= medioPixel
    }

    /// Pone un visor donde se mira.
    func colocar(_ v: ScrollVisor) {
        guard let e = encuadre, let d = v.documentView?.frame.size, let ajustado = v.aumentoAjustado, d.width > 0, d.height > 0 else { return }
        colocando = true
        defer { colocando = false }
        let a = min(max(e.aumento ?? ajustado, v.minMagnification), v.maxMagnification)
        if v.magnification != a { v.magnification = a }
        v.contentView.scroll(to: e.origen(documento: d, hueco: v.contentView.frame.size, aumento: a))
        v.reflectScrolledClipView(v.contentView)
        if v === activo { alCambiarAumento(a) }
    }
}
