import Foundation

/// Una proporción de recorte con el nombre que le puso quien la usa (T099): `ancho` × `alto` tal cual, así que 9 × 16 es vertical.
public struct ProporcionPropia: Codable, Equatable, Identifiable, Sendable {
    public let nombre: String
    public let ancho: Double
    public let alto: Double
    public var id: String { nombre }

    public init(nombre: String, ancho: Double, alto: Double) {
        self.nombre = nombre
        self.ancho = ancho
        self.alto = alto
    }

    /// Lo que se teclea: «3», «2,5» o «2.5». Ni signos, ni exponentes, ni separador de miles.
    public static func numero(_ s: String) -> Double? {
        let t = s.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")
        guard !t.isEmpty, t.allSatisfy({ $0 == "." || ("0"..."9").contains($0) }) else { return nil }
        return Double(t)
    }

    /// Un número como se teclea: sin ceros de más y con coma.
    public static func texto(_ v: Double) -> String {
        let s = v == v.rounded() && abs(v) < 1e15 ? String(format: "%.0f", v) : "\(v)"
        return s.replacingOccurrences(of: ".", with: ",")
    }

    /// Si `crop.aspect` la acepta: de 1:20 a 20:1, y sin que un lado se quede en cero centésimas, que es como se guarda.
    public static func vale(_ x: Double, _ y: Double) -> Bool {
        guard x.isFinite, y.isFinite, x > 0, y > 0, (1.0 / 20...20).contains(x / y) else { return false }
        return [x, y].allSatisfy { (1...Double(UInt32.max)).contains(($0 * 100).rounded()) }
    }

    /// La que hay bloqueada en un recorte (en centésimas), en cualquier orientación.
    func es(_ p: [Int]) -> Bool {
        let a = Int((ancho * 100).rounded()), b = Int((alto * 100).rounded())
        return p == [a, b] || p == [b, a]
    }
}

/// Las proporciones propias, en el orden en que se guardaron. Son de la app y no de una foto: van en sus preferencias.
public struct ProporcionesPropias: Equatable, Sendable {
    public struct Fallo: Error, Equatable, CustomStringConvertible {
        public let description: String
    }

    public static let largoNombre = 64
    public private(set) var todas: [ProporcionPropia] = []

    public init() {}

    /// Las de las preferencias: la que no se entienda o no valga se queda fuera, y las demás siguen.
    public init(json: Data?, deFabrica: [ProporcionRecorte]) {
        struct Quiza: Decodable {
            let p: ProporcionPropia?
            init(from d: Decoder) throws { p = try? ProporcionPropia(from: d) }
        }
        for q in json.flatMap({ try? JSONDecoder().decode([Quiza].self, from: $0) }) ?? [] {
            if let p = q.p { try? guardar(p.nombre, p.ancho, p.alto, deFabrica: deFabrica) }
        }
    }

    public var json: Data { (try? JSONEncoder().encode(todas)) ?? Data("[]".utf8) }

    public mutating func guardar(_ nombre: String, _ ancho: Double, _ alto: Double, deFabrica: [ProporcionRecorte]) throws {
        let n = nombre.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !n.isEmpty else { throw Fallo(description: "Ponle un nombre.") }
        guard n.count <= Self.largoNombre else { throw Fallo(description: "El nombre pasa de \(Self.largoNombre) letras.") }
        guard ProporcionPropia.vale(ancho, alto) else { throw Self.noVale }
        let igual = { (o: String) in o.compare(n, options: [.caseInsensitive]) == .orderedSame }
        guard !deFabrica.contains(where: { igual($0.nombre) || igual($0.id) }) else { throw Fallo(description: "«\(n)» ya está en el menú: elige otro nombre.") }
        guard !todas.contains(where: { igual($0.nombre) }) else { throw Fallo(description: "Ya tienes una que se llama «\(n)».") }
        todas.append(.init(nombre: n, ancho: ancho, alto: alto))
    }

    public mutating func quitar(_ nombre: String) { todas.removeAll { $0.nombre == nombre } }

    public static let noVale = Fallo(description: "Hacen falta dos números positivos, y que un lado no pase de 20 veces el otro.")
}

/// Lo que se teclea en la hoja de «Otra proporción…».
public struct BorradorProporcion: Equatable, Sendable {
    public var ancho: String
    public var alto: String
    public var nombre = ""
    public var error: String?

    /// Empieza en la que esté bloqueada (el motor la da en centésimas), o en 3 × 2.
    public init(bloqueada p: [Int]?) {
        let v = p.map { $0.map { Double($0) / 100 } } ?? [3, 2]
        ancho = ProporcionPropia.texto(v.first ?? 3)
        alto = ProporcionPropia.texto(v.count == 2 ? v[1] : 2)
    }

    public var medida: (Double, Double)? {
        guard let x = ProporcionPropia.numero(ancho), let y = ProporcionPropia.numero(alto), ProporcionPropia.vale(x, y) else { return nil }
        return (x, y)
    }
}
