import Foundation

/// La marca de una foto al elegir (T078, DT110), con los nombres del motor (los de Lightcraft).
public enum Marca: String, Codable, Sendable, CaseIterable, Hashable {
    case buena = "pick", ninguna = "none", descartada = "reject"

    public var nombre: String {
        switch self {
        case .buena: "Buena"
        case .ninguna: "Sin marca"
        case .descartada: "Descartada"
        }
    }
}

/// Lo que se decide de una foto: su marca y sus estrellas (0–5).
public struct MarcasFoto: Equatable, Sendable, Hashable {
    public var marca: Marca
    public var estrellas: Int
    public init(marca: Marca = .ninguna, estrellas: Int = 0) {
        self.marca = marca
        self.estrellas = estrellas
    }
}

extension MarcasFoto {
    /// En palabras, para leerlo y para VoiceOver: «Buena, 3 estrellas»; vacío si no hay nada.
    public var frase: String {
        [marca == .ninguna ? nil : marca.nombre, estrellas == 0 ? nil : "\(estrellas) estrella\(estrellas == 1 ? "" : "s")"]
            .compactMap { $0 }.joined(separator: ", ")
    }
}

/// Lo que hace una tecla de elegir, con las de Lightcraft y Lightroom: Z buena, X descartada, U sin marca y de 0 a 5 las estrellas.
public enum OrdenMarca: Equatable, Sendable {
    case marca(Marca), estrellas(Int)

    /// La de una tecla: `letra` es la que da sin modificadores; `codigo`, su sitio. En un teclado francés las cifras van con ⇧ y
    /// la tecla del 3 da «"»: para ellas vale también el sitio.
    public static func de(letra: String, codigo: UInt16) -> OrdenMarca? {
        switch letra.lowercased() {
        case "z": .marca(.buena)
        case "x": .marca(.descartada)
        case "u": .marca(.ninguna)
        case "0", "1", "2", "3", "4", "5": Int(letra).map(OrdenMarca.estrellas)
        default: ([29: 0, 18: 1, 19: 2, 20: 3, 21: 4, 23: 5] as [UInt16: Int])[codigo].map(OrdenMarca.estrellas)
        }
    }

    public func aplicada(a m: MarcasFoto) -> MarcasFoto {
        switch self {
        case let .marca(x): MarcasFoto(marca: x, estrellas: m.estrellas)
        case let .estrellas(n): MarcasFoto(marca: m.marca, estrellas: n)
        }
    }

    /// El nombre del paso de deshacer.
    public var nombre: String {
        switch self {
        case .marca(.buena): "Marcar como buena"
        case .marca(.descartada): "Descartar"
        case .marca(.ninguna): "Quitar la marca"
        case .estrellas(0): "Quitar las estrellas"
        case let .estrellas(n): "Poner \(n) estrella\(n == 1 ? "" : "s")"
        }
    }
}

extension Foto {
    public var marcas: MarcasFoto { MarcasFoto(marca: flag, estrellas: rating) }
}

/// Qué fotos se ven: las de alguna de estas marcas (ninguna elegida, todas) y con estas estrellas o más.
public struct FiltroFotos: Equatable, Sendable {
    public var marcas: Set<Marca>
    public var estrellas: Int
    public init(marcas: Set<Marca> = [], estrellas: Int = 0) {
        self.marcas = marcas
        self.estrellas = estrellas
    }

    public var activo: Bool { (!marcas.isEmpty && marcas.count < Marca.allCases.count) || estrellas > 0 }

    public func pasa(_ f: Foto) -> Bool { (marcas.isEmpty || marcas.contains(f.flag)) && f.rating >= estrellas }

    /// Lo que se ve con él, en palabras: «buenas o sin marca, con 3 estrellas o más».
    public var frase: String {
        var p: [String] = []
        if !marcas.isEmpty, marcas.count < Marca.allCases.count {
            let nombres = [(Marca.buena, "buenas"), (.ninguna, "sin marca"), (.descartada, "descartadas")]
            p.append(nombres.filter { marcas.contains($0.0) }.map(\.1).joined(separator: " o "))
        }
        if estrellas > 0 { p.append("con \(estrellas) estrella\(estrellas == 1 ? "" : "s")\(estrellas == 5 ? "" : " o más")") }
        return p.isEmpty ? "todas" : p.joined(separator: ", ")
    }
}

/// La foto activa y las elegidas en Studio, y cómo quedan cuando cambia lo que se ve. Ninguna elegida puede quedar oculta: lo
/// que se exporta o se corrige «a las 12 elegidas» son doce que se ven.
public struct Eleccion: Equatable, Sendable {
    public var activa: Int64?
    public var elegidas: Set<Int64>
    public init(activa: Int64?, elegidas: Set<Int64>) {
        self.activa = activa
        self.elegidas = elegidas
    }

    /// El orden de Studio: cada carrete (en el orden dado) con sus fotos por número, y después las sueltas como se importaron.
    public static func orden(_ fotos: [Foto], carretes: [Int64]) -> [Foto] {
        var grupos: [Int64: [Foto]] = [:], sueltas: [Foto] = []
        for f in fotos { if let r = f.roll_id { grupos[r, default: []].append(f) } else { sueltas.append(f) } }
        return carretes.flatMap { (grupos[$0] ?? []).sorted { ($0.number ?? .max, $0.id) < ($1.number ?? .max, $1.id) } } + sueltas
    }

    /// La primera foto visible después (o antes) de una, en el orden de Studio; ella puede estar oculta. `nil` si no hay.
    public static func vecina(de id: Int64, atras: Bool = false, orden: [Foto], filtro: FiltroFotos) -> Int64? {
        guard let i = orden.firstIndex(where: { $0.id == id }) else { return nil }
        return atras ? orden[..<i].last(where: filtro.pasa)?.id : orden[(i + 1)...].first(where: filtro.pasa)?.id
    }

    /// ← y →: la visible anterior o siguiente. En el extremo, la activa se queda; si está oculta, va a la que haya al otro lado.
    /// Sin activa, → da la primera y ←, la última.
    public func moviendo(atras: Bool, orden: [Foto], filtro: FiltroFotos) -> Int64? {
        guard let a = activa, let f = orden.first(where: { $0.id == a }) else {
            return atras ? orden.last(where: filtro.pasa)?.id : orden.first(where: filtro.pasa)?.id
        }
        if let v = Self.vecina(de: a, atras: atras, orden: orden, filtro: filtro) { return v }
        return filtro.pasa(f) ? a : Self.vecina(de: a, atras: !atras, orden: orden, filtro: filtro)
    }

    /// Cómo queda al cambiar el filtro, o las marcas de `marcadas` (`orden` ya las lleva). Si la activa deja de verse, o con
    /// `avanzar`, se pasa a la primera visible tras la última marcada: una vez, se oculte o no. Si no queda ninguna a la vista,
    /// la activa no cambia (su foto sigue abierta) y no hay elegidas. Sin activa (se quitó la que se veía con las demás ocultas),
    /// la primera que se vea.
    public func alCambiar(marcadas: [Int64] = [], avanzar: Bool = false, orden: [Foto], filtro: FiltroFotos) -> Eleccion {
        let visibles = Set(orden.lazy.filter(filtro.pasa).map(\.id))
        var e = Eleccion(activa: activa, elegidas: elegidas.intersection(visibles))
        guard let a = activa else {
            guard let primera = orden.first(where: filtro.pasa)?.id else { return e }
            return Eleccion(activa: primera, elegidas: e.elegidas.union([primera]))
        }
        let seVe = visibles.contains(a)
        if avanzar || !seVe {
            let suyas = Set(marcadas)
            let desde = orden.last { suyas.contains($0.id) }?.id ?? a
            let otra = Self.vecina(de: desde, orden: orden, filtro: filtro)
                ?? (seVe ? a : Self.vecina(de: desde, atras: true, orden: orden, filtro: filtro))
            if let otra {
                e.activa = otra
                if !e.elegidas.contains(otra) { e.elegidas = [otra] }
            }
        } else {
            e.elegidas.insert(a)
        }
        return e
    }
}

extension BibliotecaMotor {
    /// Pone la marca y las estrellas de varias fotos, todas o ninguna, y las devuelve como quedan (T078).
    public func marcar(_ marcas: [(foto: Int64, marcas: MarcasFoto)]) throws -> [Foto] {
        let m = marcas.map { ["id": $0.foto, "flag": $0.marcas.marca.rawValue, "rating": $0.marcas.estrellas] as [String: Any] }
        return try decodificar([Foto].self, pedir("set_marks", ["marks": m]))
    }
}
