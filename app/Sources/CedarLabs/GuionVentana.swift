import AppKit

/// Lo que tapa la ventana mientras corre el guion (T043). Tapada, macOS dice que no está «a la vista» y SwiftUI deja de ponerla
/// al día: un paso que espera un cambio en ella falla sin que la app tenga la culpa. Aquí se apunta cuándo pasa y qué hay encima.
@MainActor
final class VigiaVentana: NSObject {
    private(set) var tapadas: [String] = []
    /// Cuándo ha dejado CedarLabs de ser la app de delante, y quién lo era (T106): entonces no llegan sucesos solos, y lo que un paso espera de ellos falla.
    private(set) var detras: [String] = []

    func empieza() {
        NotificationCenter.default.addObserver(self, selector: #selector(cambia), name: NSWindow.didChangeOcclusionStateNotification, object: nil)
        guard !SinMirar.puesto else { return }
        NotificationCenter.default.addObserver(self, selector: #selector(apuntaDetras), name: NSApplication.didResignActiveNotification, object: nil)
    }

    /// La que empieza tapada o detrás no da ningún cambio que lo diga: se mira cuando ya ha tenido tiempo de ponerse delante.
    func miraElPrincipio() {
        guard !SinMirar.puesto else { return }
        if tapadas.isEmpty, let w = NSApp.windows.first(where: { $0.isVisible && $0.frame.width > 600 }), !w.occlusionState.contains(.visible) { apuntaTapada(w) }
        if detras.isEmpty, !NSApp.isActive { apuntaDetras() }
    }

    @objc private func apuntaDetras() {
        let s = "CedarLabs no es la app de delante: lo es \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "ninguna")"
        Guion.traza(s)
        detras.append(s)
    }

    private func apuntaTapada(_ w: NSWindow) {
        let s = "la ventana deja de verse; encima: \(Self.encima(de: w)); en el espacio activo: \(w.isOnActiveSpace)"
        Guion.traza(s)
        tapadas.append(s)
    }

    func acaba() { NotificationCenter.default.removeObserver(self) }

    @objc private func cambia(_ n: Notification) {
        guard let w = n.object as? NSWindow, w.isVisible, w.frame.width > 600 else { return }
        if w.occlusionState.contains(.visible) { Guion.traza("la ventana vuelve a verse") } else { apuntaTapada(w) }
    }

    /// Las ventanas que hay encima, de quién son, en qué nivel y dónde. Los títulos no se piden: harían falta permisos.
    static func encima(de w: NSWindow) -> String {
        let l = CGWindowListCopyWindowInfo([.optionOnScreenAboveWindow], CGWindowID(w.windowNumber)) as? [[String: Any]] ?? []
        let v = l.map { d -> String in
            let r = (d[kCGWindowBounds as String] as? NSDictionary).flatMap { CGRect(dictionaryRepresentation: $0) } ?? .zero
            return "\(d[kCGWindowOwnerName as String] ?? "?") nivel \(d[kCGWindowLayer as String] ?? "?") alfa \(d[kCGWindowAlpha as String] ?? "?") "
                + "\(Int(r.width))×\(Int(r.height)) en \(Int(r.minX)),\(Int(r.minY))"
        }
        return v.isEmpty ? "nada" : v.joined(separator: "; ")
    }
}
