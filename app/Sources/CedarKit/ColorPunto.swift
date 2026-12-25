import CCedarBridge
import CoreGraphics
import Foundation

/// Lo que cambia de un color al arrastrarlo sobre la foto (T081): los nombres son los de Lightcraft.
public enum ArrastreColor: String, CaseIterable, Sendable, Identifiable {
    case tono = "hue", saturacion = "sat", luminancia = "lum"
    public var id: String { rawValue }
    public var nombre: String {
        switch self {
        case .tono: "Tono"
        case .saturacion: "Saturación"
        case .luminancia: "Luminancia"
        }
    }
}

/// Un color de la foto, medido donde actúa la herramienta: luz, croma y tono de OkLCh, y los deslizadores que mueve arrastrar ahí.
public struct ColorMedido: Codable, Equatable, Sendable {
    public struct Banda: Codable, Equatable, Sendable {
        public let id: String
        /// Lo que se mueve frente a la que más, de 0 a 1.
        public let peso: Double
    }
    public let lum: Double, chroma: Double, hue: Double
    public let bandas: [Banda]
}

/// Los colores cogidos de una foto, para dibujarlos (`cedar_develop_point_colors_json`).
public struct VistaPuntosColor: Decodable, Equatable, Sendable {
    public struct Punto: Decodable, Equatable, Sendable {
        /// El que se cogió y en qué se convierte, en sRGB de 0 a 1.
        public let color: [Double], queda: [Double]
        /// Si no cambia nada.
        public let neutro: Bool
        public let controles: [ControlInspector]
    }
    public let puntos: [Punto]
    public let maximo: Int
    /// Por qué ahora no actúan (en blanco y negro).
    public let motivo: String?
}

extension ControlInspector {
    /// Si es de un color cogido.
    public static func esDePunto(_ id: String) -> Bool { id.hasPrefix("pointColor.") }
    /// Si dice hasta dónde llega un color cogido, y no qué se le hace.
    public static func esDeAlcance(_ id: String) -> Bool { esDePunto(id) && (id.hasSuffix(".range") || id.hasSuffix("Range")) }
}

extension DocumentoRevelado {
    public func vistaPuntosColor() throws -> VistaPuntosColor {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_point_colors_json(json(), &j, $0) }
        return try decodificar(VistaPuntosColor.self, tomar(j))
    }

    private func color(_ orden: String, _ p: some Encodable) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        let texto = String(decoding: try JSONEncoder().encode(p), as: UTF8.self)
        try llamar { cedar_develop_color(json(), orden, texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento con un color cogido más, el último, sin que la foto cambie todavía.
    public func cogiendo(_ c: ColorMedido) throws -> DocumentoRevelado { try color("pointColor.pick", c) }

    public func sinColor(_ i: Int) throws -> DocumentoRevelado { try color("pointColor.delete", ["index": i]) }

    /// El documento con las bandas de `c` movidas: `cuanto` la que más pesa, y su vecina lo que le toque.
    public func arrastrando(_ que: ArrastreColor, _ c: ColorMedido, _ cuanto: Double) throws -> DocumentoRevelado {
        struct Orden: Encodable { let target: String, lum: Double, chroma: Double, hue: Double, delta: Double }
        return try color("develop.targeted", Orden(target: que.rawValue, lum: c.lum, chroma: c.chroma, hue: c.hue, delta: cuanto))
    }
}

extension SesionMotor {
    /// El color que hay en el punto (`x`, `y`) de la vista, de 0 a 1: el que recibiría uno cogido ahí o, con `arrastre`, el que recibe
    /// la mezcla de color. Arrastrar sobre un gris es un error que lo dice.
    public func color(en doc: DocumentoRevelado, x: Double, y: Double, arrastre: ArrastreColor? = nil) throws -> ColorMedido {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_color_at(puntero, doc.json(), arrastre?.rawValue ?? "point", x, y, &j, $0) }
        return try decodificar(ColorMedido.self, tomar(j))
    }

    /// La vista de 8 bits con lo que alcanza un color cogido como es, y lo demás en gris y más oscuro. Bloquea el hilo que llama.
    public func revelarAlcance(_ doc: DocumentoRevelado, punto: Int, ladoMayor: Int, cancelacion: Cancelacion? = nil, paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar { cedar_session_render_point_range(puntero, json, UInt32(clamping: punto), UInt32(ladoMayor), cancelacion?.puntero, &b, $0) }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }
}
