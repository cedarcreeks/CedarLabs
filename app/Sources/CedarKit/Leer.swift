import CCedarBridge
import CoreGraphics
import Foundation

/// Leer la foto (T086, DT117): lo que hay bajo el puntero, los medidores y los datos de la toma. Las cuentas son del motor
/// (`cedar_develop::leer`); aquí, cómo se dicen.

/// Lo que se enseña arriba del inspector.
public enum Medidor: String, CaseIterable, Sendable {
    case histograma, lab, onda, vectorscopio

    public var nombre: String {
        switch self {
        case .histograma: "RGB"
        case .lab: "Lab"
        case .onda: "Onda"
        case .vectorscopio: "Vector"
        }
    }
    public var ayuda: String {
        switch self {
        case .histograma: "Cuántos píxeles hay de cada valor, sin decir dónde."
        case .lab: "Histograma en L*a*b*: la luz por un lado y el color por otro. a* va del verde al magenta y b* del azul al amarillo, y la raya es el gris: si lo que debería ser gris cae a un lado, hay una dominante."
        case .onda: "Forma de onda: de izquierda a derecha, la foto; de abajo arriba, sus valores en rojo, verde y azul. Si en las sombras los tres no están a la misma altura, la dominante está ahí."
        case .vectorscopio: "Vectorscopio: el centro es gris, el ángulo es el tono y la distancia, lo vivo que es. La línea es la de la piel."
        }
    }
}

/// Cuántos píxeles hay de cada L*, a* y b* (T095).
public struct HistogramaLab: Decodable, Equatable, Sendable {
    public let l: [Int]
    public let a: [Int]
    public let b: [Int]
    public let total: Int

    public init(l: [Int], a: [Int], b: [Int], total: Int) { (self.l, self.a, self.b, self.total) = (l, a, b, total) }

    /// Una de las tres, con los valores que enseña: en a* y b*, los que caben en sRGB (de −108 a +98).
    public struct Banda: Sendable {
        public let nombre: String
        public let rango: ClosedRange<Int>
        public let cuentas: [Int]

        /// Dónde cae un valor, de 0 a 1 de izquierda a derecha.
        public func sitio(_ v: Double) -> Double {
            min(max((v - Double(rango.lowerBound)) / Double(rango.count - 1), 0), 1)
        }
        /// Las alturas, de 0 a 1, en raíz cuadrada como el histograma RGB: lo que hay poco también se ve. En la luz, el negro y el
        /// blanco del todo no mandan en la escala.
        public var alturas: [Double] {
            let medio = rango.lowerBound == 0 ? cuentas.dropFirst().dropLast() : cuentas[...]
            let tope = max(1, Double(medio.max() ?? 1).squareRoot())
            return cuentas.map { min(Double($0).squareRoot() / tope, 1) }
        }
    }

    public var bandas: [Banda] {
        let r = -112...112, color = { (v: [Int]) in Array(v[(r.lowerBound + 128)...(r.upperBound + 128)]) }
        return [Banda(nombre: "L*", rango: 0...100, cuentas: l), Banda(nombre: "a*", rango: r, cuentas: color(a)),
                Banda(nombre: "b*", rango: r, cuentas: color(b))]
    }
}

/// Un número en español, con su signo menos y sin «−0».
private func numero(_ v: Double, _ decimales: Int, signo: Bool = false) -> String {
    let p = pow(10, Double(decimales)), r = (v * p).rounded() / p
    let s = String(format: "%.\(decimales)f", abs(r)).replacingOccurrences(of: ".", with: ",")
    return r < 0 ? "−" + s : signo && r > 0 ? "+" + s : s
}

/// Lo que hay en un punto de la vista.
public struct LecturaPunto: Decodable, Equatable, Sendable {
    public struct Punto: Decodable, Equatable, Sendable {
        /// De 0 a 255, en sRGB.
        public let srgb: [Int]
        public let lab: [Double]
        /// Dónde cae en el dibujo del vectorscopio, de 0 a 1 desde arriba a la izquierda.
        public let vector: [Double]
    }
    /// Lo que la película quita de luz ahí sobre lo que quita sin exponer.
    public struct Densidad: Decodable, Equatable, Sendable {
        public let sobreBase: [Double]
        public let sinImagen: Bool
        public let elegida: Bool
        enum CodingKeys: String, CodingKey { case sobreBase = "sobre_base", sinImagen = "sin_imagen", elegida }
    }
    public let punto: Punto
    public let densidad: Densidad?

    public var rgb: String { zip(["R", "G", "B"], punto.srgb).map { "\($0) \($1)" }.joined(separator: "  ") }
    public var lab: String { zip(["L*", "a*", "b*"], punto.lab).map { "\($0) \(numero($1, 0))" }.joined(separator: "  ") }
}

extension LecturaPunto.Densidad {
    public var valores: String { zip(["R", "G", "B"], sobreBase).map { "\($0) \(numero($1, 2))" }.joined(separator: "  ") }
}

/// Lo que se dibuja encima de los medidores, en partes del dibujo desde arriba a la izquierda.
public struct GuiasMedidores: Decodable, Equatable, Sendable {
    public struct Color: Decodable, Equatable, Sendable {
        public let nombre: String
        public let en: [Double]
    }
    public let colores: [Color]
    public let piel: [Double]
    /// Dónde empieza y acaba cada canal de la forma de onda.
    public let canales: [[Double]]

    public static func delMotor() throws -> GuiasMedidores {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_scope_guides_json(&j, $0) }
        return try decodificar(GuiasMedidores.self, tomar(j))
    }

    /// Dónde se ve un punto de la foto en la forma de onda: uno por canal. `x`, de 0 a 1 en la vista.
    public func enLaOnda(x: Double, srgb: [Int]) -> [CGPoint] {
        zip(canales, srgb).map { c, v in CGPoint(x: c[0] + min(max(x, 0), 1) * (c[1] - c[0]), y: 1 - Double(v) / 255) }
    }
}

/// Con qué y cómo se hizo una foto. Lo que el fichero no dice, `nil`.
public struct FichaToma: Decodable, Equatable, Sendable {
    public let camara: String?
    public let objetivo: String?
    public let focal: Double?
    public let focal_35: Double?
    /// Segundos.
    public let exposicion: Double?
    public let f: Double?
    public let iso: Int?
    public let compensacion: Double?
    public let programa: Int?
    public let flash: Bool?
    public let fecha: String?
    public let titulo: String?
    public let pie: String?
    public let palabras: [String]
    public let autor: String?
    public let derechos: String?
    public let ubicacion: Bool
    /// Lo que se eligió en la cámara para la imagen, en una Fujifilm (T098), y de qué receta de las de aquí es.
    public let ajustes_camara: [RecetaCamara.Ajuste]?
    public let receta: Receta?

    /// La receta de cámara con que se hizo la foto, y en qué se aparta de su ficha.
    public struct Receta: Decodable, Equatable, Sendable {
        public struct Cambio: Decodable, Equatable, Sendable {
            public let nombre: String
            public let valor: String
            public let ficha: String
        }

        public let id: String
        public let nombre: String
        public let cambia: [Cambio]

        /// «Eggers», o «Eggers, con claridad 0 en vez de +3».
        public var dicha: String {
            guard !cambia.isEmpty else { return nombre }
            return "\(nombre), con " + cambia.map { "\($0.nombre.lowercased()) \($0.valor) en vez de \($0.ficha)" }.joined(separator: " y ")
        }
    }

    public struct Fila: Equatable, Identifiable, Sendable {
        public let nombre: String
        public let valor: String
        public var id: String { nombre }
    }

    /// Lo que dice el fichero, en el orden en que se busca.
    public var filas: [Fila] {
        let programas = [1: "manual", 2: "programa", 3: "prioridad a la abertura", 4: "prioridad a la velocidad"]
        let toma = [exposicion.flatMap(Self.velocidad), f.map { "f/\(numero($0, $0 == $0.rounded() ? 0 : 1))" }, iso.map { "ISO \($0)" }]
        var focales = focal.map { "\(numero($0, $0 == $0.rounded() ? 0 : 1)) mm" }
        if let a = focales, let eq = focal_35, let f = focal, abs(eq - f) > 0.5 { focales = "\(a) (como \(numero(eq, 0)) en 35 mm)" }
        let filas: [(String, String?)] = [
            ("Cámara", camara), ("Objetivo", objetivo), ("Focal", focales),
            ("Exposición", toma.contains { $0 != nil } ? toma.compactMap { $0 }.joined(separator: " · ") : nil),
            ("Compensación", compensacion.flatMap { abs($0) < 0.005 ? nil : "\(numero($0, 1, signo: true)) EV" }),
            ("Modo", programa.flatMap { programas[$0] }),
            ("Flash", flash.map { $0 ? "disparado" : "no" }), ("Receta", receta?.dicha),
            ("Fecha", fecha.map(Self.dia)), ("Título", titulo), ("Pie", pie),
            ("Palabras clave", palabras.isEmpty ? nil : palabras.joined(separator: ", ")),
            ("Autor", autor), ("Derechos", derechos),
            ("Ubicación", ubicacion ? "el fichero la lleva" : nil),
        ]
        return filas.compactMap { n, v in v.map { Fila(nombre: n, valor: $0) } }
    }

    /// Lo que se escribe sobre la foto (T088, V6): 1, el fichero; 2, la toma; con 0, nada. Lo que no se sabe no sale.
    public static func sobreLaFoto(_ nivel: Int, nombre: String, tamano: CGSize?, toma: FichaToma?) -> [String] {
        func de(_ n: String) -> String? { toma?.filas.first { $0.nombre == n }?.valor }
        let filas: [String?]
        switch nivel {
        case 1: filas = [de("Fecha"), tamano.map { "\(Int($0.width.rounded())) × \(Int($0.height.rounded()))" }]
        case 2: filas = [[de("Exposición"), de("Focal")].compactMap { $0 }.joined(separator: " · "), de("Cámara"), de("Objetivo")]
        default: return []
        }
        return [nombre] + filas.compactMap { $0 }.filter { !$0.isEmpty }
    }

    /// «1/250 s», «0,5 s», «2 s».
    static func velocidad(_ s: Double) -> String? {
        guard s > 0, s.isFinite else { return nil }
        if s < 0.3 { return "1/\(Int((1 / s).rounded())) s" }
        return "\(numero(s, s == s.rounded() ? 0 : 1)) s"
    }

    /// «21 jun 2026, 19:05», la hora de la cámara; «jun 1987» o «1987» si no se sabe más, y sin hora a las cero en punto, que es lo
    /// que queda de un día sin ella. Una fecha que no se entiende, tal cual.
    static func dia(_ iso: String) -> String {
        let f = DateFormatter()
        if iso.count == 7, iso.dropFirst(4).first == "-" {
            f.locale = Locale(identifier: "en_US_POSIX")
            f.timeZone = TimeZone(identifier: "UTC")
            f.dateFormat = "yyyy-MM"
            guard let d = f.date(from: iso) else { return iso }
            f.locale = Locale(identifier: "es_ES")
            f.dateFormat = "MMM yyyy"
            return f.string(from: d)
        }
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        let conHora = iso.count >= 19
        f.dateFormat = conHora ? "yyyy-MM-dd'T'HH:mm:ss" : "yyyy-MM-dd"
        guard let d = f.date(from: String(iso.prefix(conHora ? 19 : 10))) else { return iso }
        f.locale = Locale(identifier: "es_ES")
        f.dateFormat = !conHora || iso.dropFirst(11).hasPrefix("00:00:00") ? "d MMM yyyy" : "d MMM yyyy, HH:mm"
        return f.string(from: d)
    }
}

extension SesionMotor {
    /// Lo que hay en un punto de la vista de `doc`, de 0 a 1. Hace falta que se esté enseñando. Bloquea ~13 ms.
    public func leer(_ doc: any DocumentoMotor, x: Double, y: Double) throws -> LecturaPunto {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_read_point_json(puntero, doc.json(), x, y, &j, $0) }
        return try decodificar(LecturaPunto.self, tomar(j))
    }

    /// El histograma en L*a*b* de `doc`, de lo mismo que los dibujos.
    public func histogramaLab(de doc: any DocumentoMotor) throws -> HistogramaLab {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_lab_histogram_json(puntero, doc.json(), &j, $0) }
        return try decodificar(HistogramaLab.self, tomar(j))
    }

    /// El dibujo de un medidor de `doc`; los histogramas no lo son: los dibuja la app. Bloquea ~4 ms si la vista está puesta.
    public func dibujo(_ medidor: Medidor, de doc: any DocumentoMotor) throws -> CGImage? {
        let clase: UInt32
        switch medidor {
        case .histograma, .lab: return nil
        case .onda: clase = UInt32(CEDAR_SCOPE_WAVEFORM)
        case .vectorscopio: clase = UInt32(CEDAR_SCOPE_VECTORSCOPE)
        }
        var b = CedarImageBuffer()
        try llamar { cedar_session_scope(puntero, doc.json(), clase, &b, $0) }
        return try imagen(de: b)
    }

    /// Con qué y cómo se hizo la foto: lo escrito a mano y, en lo demás, lo que diga el fichero.
    public func toma(_ escrito: DatosFoto = DatosFoto()) throws -> FichaToma {
        var j: UnsafeMutablePointer<CChar>? = nil
        let datos = try escrito.json()
        try llamar { cedar_session_shot_json(puntero, datos, &j, $0) }
        return try decodificar(FichaToma.self, tomar(j))
    }
}
