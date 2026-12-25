import CoreGraphics
import Foundation

/// El clic en la foto y la mano que la mueve (T092), como la lupa de Lightcraft.
public enum ClicZoom {
    /// Adónde lleva un clic desde `actual`: con la foto entera (o más pequeña), al 100 %; si ya cabe a más del 100 %, al primer escalón que
    /// la acerque. Ampliada, entera. `nil`, a ninguna parte.
    public static func destino(desde actual: Double, entera: Double) -> PasosZoom.Destino? {
        guard actual.isFinite, actual > 0, entera.isFinite, entera > 0 else { return nil }
        if actual > entera * (1 + PasosZoom.mismo) { return .entera }
        return PasosZoom.escalones.first { $0 >= 1 && $0 > entera * (1 + PasosZoom.mismo) }.map { .aumento($0) }
    }

    /// Dónde empieza lo visible, en las medidas del documento, para que `punto` quede a `en` puntos de pantalla de la esquina del hueco.
    /// No se enseña más allá del borde, y una foto que cabe va centrada.
    public static func origen(punto p: CGPoint, en q: CGPoint, documento d: CGSize, hueco: CGSize, aumento a: CGFloat) -> CGPoint {
        CGPoint(x: EncuadreVisor.empieza(p.x - q.x / a, largo: d.width, hueco: hueco.width / a),
                y: EncuadreVisor.empieza(p.y - q.y / a, largo: d.height, hueco: hueco.height / a))
    }

    /// Lo que se ve de la foto, de 0 a 1; `nil` si se ve entera: el marco del navegador.
    public static func marco(visible v: CGRect, documento d: CGSize) -> CGRect? {
        guard d.width > 0, d.height > 0, v.width > 0, v.height > 0 else { return nil }
        let r = v.intersection(CGRect(origin: .zero, size: d))
        // Medio punto de holgura: lo visible llega redondeado.
        guard !r.isNull, r.width < d.width - 0.5 || r.height < d.height - 0.5 else { return nil }
        return CGRect(x: r.minX / d.width, y: r.minY / d.height, width: r.width / d.width, height: r.height / d.height)
    }
}

/// La barra espaciadora con una herramienta abierta: presta la mano mientras está apretada; un toque corto sin usar el ratón alterna el zoom.
public struct ManoPrestada: Equatable, Sendable {
    /// Lo más que dura un toque, en segundos (el de Lightcraft).
    public static let toque = 0.4
    private var desde: Double?
    private var usada = false
    public init() {}
    public var puesta: Bool { desde != nil }

    public mutating func baja(_ t: Double) { if desde == nil { (desde, usada) = (t, false) } }
    /// Se ha pulsado el ratón con ella.
    public mutating func usar() { if puesta { usada = true } }
    /// La tecla sube; devuelve si fue un toque.
    public mutating func sube(_ t: Double) -> Bool {
        defer { (desde, usada) = (nil, false) }
        return desde.map { !usada && t - $0 <= Self.toque } ?? false
    }
    /// Se cierra la herramienta, sale una hoja o la app deja de estar delante.
    public mutating func soltar() { (desde, usada) = (nil, false) }
}
