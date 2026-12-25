import CCedarBridge
import Foundation

/// Los canales de la curva de puntos (T080): la general y la de cada color, que actúa sobre lo que deja la general.
public enum CanalCurva: String, CaseIterable, Sendable, Identifiable {
    case general = "master", rojo = "red", verde = "green", azul = "blue"
    public var id: String { rawValue }
    public var nombre: String {
        switch self {
        case .general: "General"
        case .rojo: "Rojo"
        case .verde: "Verde"
        case .azul: "Azul"
        }
    }
    /// Cómo se llama en el menú de deshacer.
    public var paso: String { self == .general ? "Curva" : "Curva del \(nombre.lowercased())" }
}

/// Las curvas que ya vienen hechas, las de Lightcraft.
public enum CurvaHecha: String, CaseIterable, Sendable {
    case recta = "Linear", medio = "Medium Contrast", fuerte = "Strong Contrast"
    public var nombre: String {
        switch self {
        case .recta: "Recta"
        case .medio: "Contraste medio"
        case .fuerte: "Contraste fuerte"
        }
    }
}

/// Un punto de la curva: lo que entra y lo que sale, de 0 a 1.
public struct PuntoCurva: Equatable, Hashable, Sendable, Codable {
    public var x: Double, y: Double
    public init(_ x: Double, _ y: Double) { (self.x, self.y) = (x, y) }
    public init(from d: Decoder) throws {
        var c = try d.unkeyedContainer()
        (x, y) = (try c.decode(Double.self), try c.decode(Double.self))
    }
    public func encode(to e: Encoder) throws {
        var c = e.unkeyedContainer()
        try c.encode(x)
        try c.encode(y)
    }
}

/// Los puntos de una curva y lo que se puede hacer con ellos: siempre dos o más, en orden, dentro del cuadro y sin acercarse uno a otro
/// más que `hueco`, porque entre dos puntos juntos la curva es un precipicio.
public struct PuntosCurva: Equatable, Sendable {
    /// Lo más cerca que se deja poner un punto de otro, en anchos del cuadro (`POINT_GAP` de Lightcraft).
    public static let hueco = 0.01
    /// Desde la foto, un punto así de cerca de lo que se pulsa es el que se mueve (`develop.targeted` de Lightcraft).
    public static let mismoTono = 0.03

    public private(set) var puntos: [PuntoCurva]

    public init(_ p: [PuntoCurva]) { puntos = p.count >= 2 ? p : [PuntoCurva(0, 0), PuntoCurva(1, 1)] }

    public func esExtremo(_ i: Int) -> Bool { i == 0 || i == puntos.count - 1 }

    /// El punto que coge un clic en `p`, si hay uno a `radio` o menos; `lado`, lo que mide el cuadro, en lo mismo que `radio`.
    public func cerca(de p: PuntoCurva, lado: Double, radio: Double) -> Int? {
        let d = puntos.map { hypot(($0.x - p.x) * lado, ($0.y - p.y) * lado) }
        guard let i = d.indices.min(by: { d[$0] < d[$1] }), d[i] <= radio else { return nil }
        return i
    }

    /// El más cercano en tono a una entrada, si está a `mismoTono` o menos.
    public func delTono(_ x: Double) -> Int? {
        guard let i = puntos.indices.min(by: { abs(puntos[$0].x - x) < abs(puntos[$1].x - x) }), abs(puntos[i].x - x) < Self.mismoTono else { return nil }
        return i
    }

    /// Añade un punto y dice cuál es; `nil` si no cabe porque hay otro a menos de `hueco`.
    public mutating func poner(_ p: PuntoCurva) -> Int? {
        let q = Self.dentro(p)
        guard q.x.isFinite, q.y.isFinite, !puntos.contains(where: { abs($0.x - q.x) < Self.hueco }) else { return nil }
        let i = puntos.firstIndex { $0.x > q.x } ?? puntos.count
        puntos.insert(q, at: i)
        return i
    }

    /// Lleva un punto a otro sitio, sin pasar por encima de sus vecinos ni salir del cuadro.
    public mutating func mover(_ i: Int, a p: PuntoCurva) {
        guard puntos.indices.contains(i), p.x.isFinite, p.y.isFinite else { return }
        var q = Self.dentro(p)
        let desde = i == 0 ? 0 : puntos[i - 1].x + Self.hueco, hasta = i == puntos.count - 1 ? 1 : puntos[i + 1].x - Self.hueco
        // Los que vienen de un fichero pueden estar más juntos: entonces sólo sube o baja, y subir o bajar nunca lo corre de lado.
        q.x = desde <= hasta && q.x != puntos[i].x ? min(max(q.x, desde), hasta) : puntos[i].x
        puntos[i] = q
    }

    /// Un paso de las flechas: `dx` y `dy` en 1/255, desde el número entero en que está, para que lo que se lee sea lo que hay.
    public mutating func empujar(_ i: Int, dx: Double, dy: Double) {
        guard puntos.indices.contains(i) else { return }
        let p = puntos[i]
        func paso(_ v: Double, _ d: Double) -> Double { d == 0 ? v : ((v * 255).rounded() + d) / 255 }
        mover(i, a: PuntoCurva(paso(p.x, dx), paso(p.y, dy)))
    }

    /// Quita un punto; un extremo no se quita: vuelve a su esquina.
    public mutating func quitar(_ i: Int) {
        guard puntos.indices.contains(i) else { return }
        if i == 0 { puntos[i] = PuntoCurva(0, 0) } else if i == puntos.count - 1 { puntos[i] = PuntoCurva(1, 1) } else { puntos.remove(at: i) }
    }

    private static func dentro(_ p: PuntoCurva) -> PuntoCurva { PuntoCurva(min(max(p.x, 0), 1), min(max(p.y, 0), 1)) }
}

/// La curva de una foto para dibujarla, tal como la aplica el motor (`cedar_develop_curve_json`).
public struct VistaCurva: Decodable, Equatable, Sendable {
    public struct Canal: Decodable, Equatable, Sendable {
        public let id: String
        public let puntos: [PuntoCurva]
        public let linea: [PuntoCurva]
    }
    /// Los que se ofrecen: en un negativo en blanco y negro, sólo la general y la que ya trajera puesta.
    public let canales: [Canal]
    /// La de los cuatro deslizadores, que actúa antes; `nil` si están a cero.
    public let zonas: [PuntoCurva]?
    /// La curva hecha que lleva.
    public let hecha: String?

    public func canal(_ c: CanalCurva) -> Canal? { canales.first { $0.id == c.rawValue } }
    public var ofrecidos: [CanalCurva] { canales.compactMap { CanalCurva(rawValue: $0.id) } }

    /// Lo que sale de una entrada, por la línea que se dibuja.
    public static func valor(_ linea: [PuntoCurva], en x: Double) -> Double {
        guard let primero = linea.first, let ultimo = linea.last else { return x }
        if x <= primero.x { return primero.y }
        guard x < ultimo.x, let k = linea.firstIndex(where: { $0.x >= x }), k > 0 else { return ultimo.y }
        let (a, b) = (linea[k - 1], linea[k])
        return b.x > a.x ? a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x) : b.y
    }
}

extension DocumentoRevelado {
    public func vistaCurva() throws -> VistaCurva {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_curve_json(json(), &j, $0) }
        return try decodificar(VistaCurva.self, tomar(j))
    }

    private func curva(_ orden: String, _ p: some Encodable) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        let texto = String(decoding: try JSONEncoder().encode(p), as: UTF8.self)
        try llamar { cedar_develop_curve(json(), orden, texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento con esos puntos en un canal. Una recta es no tener puntos.
    public func conCurva(_ c: CanalCurva, _ p: PuntosCurva) throws -> DocumentoRevelado {
        struct Orden: Encodable { let channel: String, points: [PuntoCurva] }
        return try curva("develop.curve", Orden(channel: c.rawValue, points: p.puntos))
    }

    /// El documento con un canal recto; sin él, los cuatro.
    public func conCurvaRecta(_ c: CanalCurva? = nil) throws -> DocumentoRevelado {
        try curva("curve.reset", ["channel": c?.rawValue ?? "point"])
    }

    public func conCurvaHecha(_ h: CurvaHecha) throws -> DocumentoRevelado { try curva("curve.applyPreset", ["name": h.rawValue]) }
}

extension SesionMotor {
    /// Cuántos píxeles entran en cada uno de los 256 niveles de la curva de un canal, dentro del recorte.
    public func histogramaDeLaCurva(_ c: CanalCurva, en doc: DocumentoRevelado) throws -> [UInt32] {
        var h = [UInt32](repeating: 0, count: 256)
        try h.withUnsafeMutableBufferPointer { b in try llamar { cedar_session_curve_histogram(puntero, doc.json(), c.rawValue, b.baseAddress, $0) } }
        return h
    }

    /// Por qué sitio de la curva de un canal, de 0 a 1, entra lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1.
    public func entradaDeLaCurva(_ c: CanalCurva, en doc: DocumentoRevelado, x: Double, y: Double) throws -> Double {
        var v = 0.0
        try llamar { cedar_session_curve_input(puntero, doc.json(), c.rawValue, x, y, &v, $0) }
        return v
    }
}
