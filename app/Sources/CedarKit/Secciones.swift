import CCedarBridge
import Foundation

/// Cómo está una sección del inspector que se puede apagar (T083, DT115).
public struct EstadoSeccion: Decodable, Equatable, Sendable {
    /// Lleva algo distinto de lo de por defecto, esté apagada o no.
    public let tocada: Bool
    /// Conserva sus valores y no cuenta.
    public let apagada: Bool

    public init(tocada: Bool, apagada: Bool) { (self.tocada, self.apagada) = (tocada, apagada) }
}

/// Lo que se le hace a una sección entera. Restablecerla también la enciende.
public enum OrdenSeccion: String, Sendable { case apagar = "section.off", encender = "section.on", restablecer = "section.reset" }

extension DocumentoRevelado {
    /// Las secciones que se pueden apagar con su material, por su id.
    public func estadoSecciones() throws -> [String: EstadoSeccion] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_sections_json(json(), &j, $0) }
        return try decodificar([String: EstadoSeccion].self, tomar(j))
    }

    /// El documento con esa sección apagada, encendida o por defecto. `ancho` y `alto`, los del original sin orientar.
    public func seccion(_ orden: OrdenSeccion, _ id: String, ancho: Int, alto: Int) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_section(json(), UInt32(clamping: ancho), UInt32(clamping: alto), orden.rawValue, id, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Si lleva alguna sección apagada: se mira el texto, que con cientos de fotos no hay que leerlas enteras.
    public var conAlgoApagado: Bool { json().contains("\"sections_off\":") }
}

extension Documento {
    public var conAlgoApagado: Bool { if case let .proceso2(d) = self { d.conAlgoApagado } else { false } }
}

/// Lo que se dice al exportar de lo que está apagado: que una foto salga sin ello no se ve en ella.
public enum NotaDeApagadas {
    /// De una foto, con los títulos de sus secciones apagadas.
    public static func una(_ titulos: [String]) -> String? {
        let t = titulos.map { "«\($0)»" }
        guard let ultimo = t.last else { return nil }
        let lista = t.count == 1 ? ultimo : t.dropLast().joined(separator: ", ") + " y " + ultimo
        return "Se exporta sin \(lista): \(t.count == 1 ? "está apagada" : "están apagadas") en esta foto."
    }

    /// De varias: `n` de `total` llevan algo apagado.
    public static func varias(_ n: Int, de total: Int) -> String? {
        n == 0 ? nil : "\(n) de las \(total) \(n == 1 ? "lleva" : "llevan") alguna sección apagada, y \(n == 1 ? "sale" : "salen") sin ella."
    }
}
