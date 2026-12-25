import Foundation

/// Lo que se escribe a mano de una foto (T018, DT145). Sale en lo que se exporta, en lugar de lo que diga su fichero; lo que no
/// está es lo que diga el fichero. El original no se toca.
public struct DatosFoto: Codable, Equatable, Hashable, Sendable {
    public var title: String?
    public var caption: String?
    public var artist: String?
    public var copyright: String?
    /// En ISO 8601, con lo que se sabe de ella: «1987», «1987-06» o el día.
    public var captured: String?
    public var camera: String?
    public var lens: String?

    public init() {}

    public enum Campo: String, CaseIterable, Sendable {
        case titulo, pie, fecha, camara, objetivo, autor, derechos

        public var nombre: String {
            switch self {
            case .titulo: "Título"
            case .pie: "Pie"
            case .fecha: "Fecha"
            case .camara: "Cámara"
            case .objetivo: "Objetivo"
            case .autor: "Autor"
            case .derechos: "Derechos"
            }
        }

        var clave: WritableKeyPath<DatosFoto, String?> & Sendable {
            switch self {
            case .titulo: \.title
            case .pie: \.caption
            case .fecha: \.captured
            case .camara: \.camera
            case .objetivo: \.lens
            case .autor: \.artist
            case .derechos: \.copyright
            }
        }
    }

    public subscript(_ c: Campo) -> String? {
        get { self[keyPath: c.clave] }
        set { self[keyPath: c.clave] = newValue }
    }

    func json() throws -> String {
        let e = JSONEncoder()
        e.outputFormatting = [.sortedKeys]
        return String(decoding: try e.encode(self), as: UTF8.self)
    }
}

/// Una fecha como se escribe aquí: «1987», «6/1987», «21/6/1987» o «21/6/1987 19:05»; también al revés, «1987-06-21».
public enum FechaEscrita {
    /// En ISO 8601, sin inventar lo que no se dice; `nil` si no se entiende o no existe.
    public static func iso(_ s: String) -> String? {
        let partes = s.split(whereSeparator: { $0 == " " || $0 == "T" || $0 == "," }).map(String.init)
        guard (1...2).contains(partes.count) else { return nil }
        let sep: Character = partes[0].contains("/") ? "/" : "-"
        var n = partes[0].split(separator: sep, omittingEmptySubsequences: false).map(String.init)
        guard (1...3).contains(n.count), n.allSatisfy({ !$0.isEmpty && $0.count <= 4 && $0.allSatisfy(\.isASCIIDigit) }) else { return nil }
        // El año, con sus cuatro cifras: «6/87» puede ser 1987, o el 6 del 87 de otra cosa. Va delante o detrás.
        if n.first?.count != 4 { n.reverse() }
        guard n[0].count == 4, n.dropFirst().allSatisfy({ $0.count <= 2 }) else { return nil }
        let v = n.compactMap(Int.init)
        guard v[0] >= 1800, v.count < 2 || (1...12).contains(v[1]) else { return nil }
        if v.count == 3 {
            var c = Calendar(identifier: .gregorian)
            c.timeZone = .gmt
            let d = DateComponents(calendar: c, year: v[0], month: v[1], day: v[2])
            guard d.isValidDate else { return nil }
        }
        let dia = ([String(format: "%04d", v[0])] + v.dropFirst().map { String(format: "%02d", $0) }).joined(separator: "-")
        guard partes.count == 2 else { return dia }
        let h = partes[1].split(separator: ":", omittingEmptySubsequences: false).map(String.init)
        guard v.count == 3, (2...3).contains(h.count), h.allSatisfy({ (1...2).contains($0.count) && $0.allSatisfy(\.isASCIIDigit) }) else { return nil }
        let t = h.compactMap(Int.init)
        guard t[0] < 24, t.dropFirst().allSatisfy({ $0 < 60 }) else { return nil }
        return dia + "T" + (t + (t.count == 2 ? [0] : [])).map { String(format: "%02d", $0) }.joined(separator: ":")
    }

    /// Como se escribiría una ISO: «6/1987», «21/6/1987 19:05». Las cero en punto no se dicen: es lo que queda de un día sin hora.
    public static func texto(_ iso: String) -> String {
        let p = iso.split(separator: "T").map(String.init)
        let dia = p.first.map { $0.split(separator: "-").compactMap { Int($0) }.reversed().map(String.init).joined(separator: "/") } ?? iso
        guard p.count == 2, !p[1].hasPrefix("00:00:00") else { return dia }
        let hora = String(p[1].prefix(8))
        return dia + " " + (hora.hasSuffix(":00") ? String(hora.prefix(5)) : hora)
    }
}

extension Character {
    var isASCIIDigit: Bool { isASCII && isNumber }
}

/// Lo que se está escribiendo de una foto o de varias a la vez: sólo cambia lo que se toca.
public struct BorradorDatos: Equatable, Sendable {
    public private(set) var fotos: [Int64: DatosFoto]
    /// Lo que se ve en cada campo.
    public private(set) var textos: [DatosFoto.Campo: String] = [:]
    private var alAbrir: [DatosFoto.Campo: String] = [:]
    /// Los campos en que las fotos no dicen lo mismo.
    public let distintos: Set<DatosFoto.Campo>
    public var error: String?

    public init(_ fotos: [Foto]) {
        self.fotos = Dictionary(fotos.map { ($0.id, $0.escrito) }, uniquingKeysWith: { a, _ in a })
        var distintos: Set<DatosFoto.Campo> = []
        for c in DatosFoto.Campo.allCases {
            let v = Set(fotos.map { $0.escrito[c] })
            if v.count > 1 { distintos.insert(c) }
            let t = v.count == 1 ? (v.first ?? nil) ?? "" : ""
            alAbrir[c] = c == .fecha && !t.isEmpty ? FechaEscrita.texto(t) : t
        }
        self.distintos = distintos
        textos = alAbrir
    }

    public subscript(_ c: DatosFoto.Campo) -> String {
        get { textos[c] ?? "" }
        set {
            // Un campo se vuelve a escribir a sí mismo al dejarlo: el aviso sólo se va si algo cambia.
            guard newValue != self[c] else { return }
            textos[c] = newValue
            error = nil
        }
    }

    public func tocado(_ c: DatosFoto.Campo) -> Bool { limpio(self[c]) != limpio(alAbrir[c] ?? "") }

    /// Cómo se entiende la fecha que se está escribiendo; vacío, si no hay ninguna.
    public var fechaEntendida: (dicha: String, vale: Bool) {
        let s = limpio(self[.fecha])
        guard !s.isEmpty else { return ("", true) }
        guard let iso = FechaEscrita.iso(s) else { return ("No existe o no se entiende. Así: 1987, 6/1987, 21/6/1987 o 21/6/1987 19:05", false) }
        return (FichaToma.dia(iso), true)
    }

    /// La cámara que se está escribiendo, sola: con otra que la del fichero, su objetivo y su toma no valen, y las pistas lo dicen.
    public var soloLaCamara: DatosFoto {
        var d = DatosFoto()
        let s = limpio(self[.camara])
        if !s.isEmpty { d.camera = s }
        return d
    }

    /// Lo que cambia de cada foto; las que se quedan igual no van.
    public func cambios() throws -> [(foto: Int64, antes: DatosFoto, despues: DatosFoto)] {
        let suyos = DatosFoto.Campo.allCases.filter(tocado)
        var pone: [DatosFoto.Campo: String] = [:]
        for c in suyos {
            let s = limpio(self[c])
            guard c == .fecha, !s.isEmpty else { pone[c] = s; continue }
            guard let iso = FechaEscrita.iso(s) else {
                throw CedarError(codigo: 5, mensaje: "Revisa la fecha: «\(s)» no existe o no se entiende.")
            }
            pone[c] = iso
        }
        return fotos.sorted { $0.key < $1.key }.compactMap { id, antes in
            var d = antes
            for (c, s) in pone { d[c] = s.isEmpty ? nil : s }
            return d == antes ? nil : (id, antes, d)
        }
    }

    private func limpio(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }
}

extension Foto {
    public var escrito: DatosFoto { info ?? DatosFoto() }
}

extension BibliotecaMotor {
    /// Pone lo escrito a mano de varias fotos, todo o nada, y las devuelve como quedan.
    public func escribir(_ datos: [(foto: Int64, datos: DatosFoto)]) throws -> [Foto] {
        let l = try datos.map { ["id": $0.foto, "info": try JSONSerialization.jsonObject(with: Data($0.datos.json().utf8))] as [String: Any] }
        return try decodificar([Foto].self, pedir("set_info", ["infos": l]))
    }
}

extension FichaToma {
    /// Lo que dice de un campo de los que se escriben a mano, como se enseña.
    public func de(_ c: DatosFoto.Campo) -> String? {
        switch c {
        case .titulo: titulo
        case .pie: pie
        case .fecha: fecha.map(Self.dia)
        case .camara: camara
        case .objetivo: objetivo
        case .autor: autor
        case .derechos: derechos
        }
    }
}

extension BorradorDatos {
    /// Lo que se ve en un campo vacío: qué saldrá si se deja así. `fichero`, sólo con una foto y abierta.
    public func pista(_ c: DatosFoto.Campo, fichero: FichaToma?) -> String {
        if distintos.contains(c) { return "varios" }
        guard fotos.count == 1, let fichero else { return "" }
        return fichero.de(c).map { "\($0) (del fichero)" } ?? ""
    }
}
