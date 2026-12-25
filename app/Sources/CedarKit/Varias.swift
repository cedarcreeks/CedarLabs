import CCedarBridge
import Foundation

/// Cambiar varias fotos a la vez, cada una desde lo suyo (T085, DT116).

/// Un control que se suma a varias fotos. Los pasos van en la escala que enseña el inspector.
public struct ControlSumable: Decodable, Equatable, Identifiable, Hashable, Sendable {
    public let id: String
    public let nombre: String
    public let paso: Double
    public let grande: Double

    /// Sin motor no hay lista, y la barra no sale.
    public static let ninguno = ControlSumable(id: "", nombre: "", paso: 0, grande: 0)

    public static func todos() throws -> [ControlSumable] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_addable_json(&j, $0) }
        return try decodificar([ControlSumable].self, tomar(j))
    }

    /// Lo que suma un botón: «−1», «+⅓», «+20».
    public static func etiqueta(_ cuanto: Double) -> String {
        let n = abs(cuanto)
        return (cuanto < 0 ? "−" : "+") + (abs(n - 1.0 / 3.0) < 1e-9 ? "⅓" : n.formatted(.number.precision(.fractionLength(0...2)).locale(Locale(identifier: "es_ES"))))
    }
}

/// Con qué ajustes se hizo una foto, leídos sin revelarla. Lo que el fichero no dice, `nil`.
public struct DatosDeLaToma: Decodable, Equatable, Sendable {
    /// Segundos.
    public let exposicion: Double?
    public let f: Double?
    public let iso: Int?
    /// Los pasos de luz que recogió; sólo si están los tres.
    public let luz: Double?

    public static func leer(ruta: String) throws -> DatosDeLaToma {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_shot_json(ruta, &j, $0) }
        return try decodificar(DatosDeLaToma.self, tomar(j))
    }
}

/// Una foto cambiada. `tope`: lo pedido no cabía en el control, y se quedó en su límite.
public struct FotoCambiada: Equatable, Sendable {
    public let documento: DocumentoRevelado
    public let tope: Bool

    public init(documento: DocumentoRevelado, tope: Bool) { (self.documento, self.tope) = (documento, tope) }
}

extension DocumentoRevelado {
    /// Con `cuanto` sumado a un `ControlSumable`, desde lo que se ve.
    public func sumando(_ id: String, _ cuanto: Double) throws -> FotoCambiada {
        var j: UnsafeMutablePointer<CChar>? = nil
        var tope = false
        try llamar { cedar_develop_add(json(), id, cuanto, &j, &tope, $0) }
        return FotoCambiada(documento: DocumentoRevelado(normalizado: tomar(j) ?? ""), tope: tope)
    }

    /// Con la exposición que iguala su luz total (la de la toma y su deslizador) a la de `referencia`.
    public func igualando(luz: Double, a referencia: DocumentoRevelado, suLuz: Double) throws -> FotoCambiada {
        var j: UnsafeMutablePointer<CChar>? = nil
        var tope = false
        try llamar { cedar_develop_match_exposure(json(), luz, referencia.json(), suLuz, &j, &tope, $0) }
        return FotoCambiada(documento: DocumentoRevelado(normalizado: tomar(j) ?? ""), tope: tope)
    }
}

/// Lo que hizo un gesto en varias fotos, para decirlo en una línea.
public struct ResumenDeVarias: Equatable, Sendable {
    public var nombre: String
    public var cambiadas = 0
    /// Las que se quedaron en el límite del deslizador, hayan cambiado o no.
    public var topes: [String] = []
    /// Por qué no se cambiaron las demás, con las fotos de cada motivo.
    public var fallos: [String: [String]] = [:]

    public init(nombre: String) { self.nombre = nombre }

    /// «Exposición +⅓ en 34 · 2 al tope · 1 sin cambiar».
    public var frase: String {
        let sin = fallos.values.map(\.count).reduce(0, +)
        var p = [cambiadas == 0 ? "\(nombre): no cambió ninguna" : "\(nombre) en \(cambiadas)"]
        if !topes.isEmpty { p.append("\(topes.count) al tope") }
        if sin > 0 { p.append("\(sin) sin cambiar") }
        return p.joined(separator: " · ")
    }

    /// Cuáles y por qué, o `nil` si han cambiado todas del todo.
    public var detalle: String? {
        var l: [String] = []
        if !topes.isEmpty { l.append("En el límite del deslizador: \(topes.joined(separator: ", ")).") }
        for (motivo, fotos) in fallos.sorted(by: { $0.key < $1.key }) { l.append("\(fotos.joined(separator: ", ")): \(motivo).") }
        return l.isEmpty ? nil : l.joined(separator: "\n")
    }
}
