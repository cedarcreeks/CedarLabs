import CCedarBridge
import Foundation

/// Una máscara del revelado (T069), como la da el motor (`cedar_develop_masks_json`): lo que enseña la lista del inspector.
public struct Mascara: Decodable, Equatable, Sendable, Identifiable {
    public struct Parte: Decodable, Equatable, Sendable {
        /// El `kind` de Lightcraft (`linear`, `radial`, `brush`, `luminanceRange`, `colorRange`), o `modelo`.
        public let clase: String
        public let operacion: String
        public let invertida: Bool
        public let nombre: String?
        /// Si es un rango de luminancia o de color, sus valores (M5).
        public private(set) var rango: Rango?

        fileprivate mutating func sinValores() { rango = rango.map { Rango(muestras: $0.muestras) } }
    }

    /// Un rango de luminancia o de color: el valor de cada deslizador, de 0 a 100, y en uno de color, los colores que lleva.
    public struct Rango: Decodable, Equatable, Sendable {
        public var desde: Double?, hasta: Double?, suavidad: Double?, amplitud: Double?
        public var muestras: Int?
    }

    public let id: Int64
    public let nombre: String
    public let visible: Bool
    public let invertida: Bool
    public private(set) var partes: [Parte]
    /// El valor de cada deslizador, por el `id` de su control (`mascara.exposure`…).
    public private(set) var ajustes: [String: Double]

    /// La misma sin los valores: lo que enseña su fila, que no cambia mientras se arrastra uno de sus deslizadores.
    public var fila: Mascara {
        var m = self
        m.ajustes = [:]
        for k in m.partes.indices { m.partes[k].sinValores() }
        return m
    }

    /// El valor de todos sus deslizadores, los de los rangos también, por el `id` de su control.
    public var valores: [String: Double] {
        var v = ajustes
        for (k, p) in partes.enumerated() {
            for (campo, x) in [("desde", p.rango?.desde), ("hasta", p.rango?.hasta), ("suavidad", p.rango?.suavidad), ("amplitud", p.rango?.amplitud)] {
                v[Self.prefijoRango + "\(k).\(campo)"] = x
            }
        }
        return v
    }

    /// Los que no están a cero, con los nombres del motor: lo que se guarda para otra (DT141). `valores`, los de una máscara por el `id`
    /// de su control; los de los rangos son de su forma y no van.
    public static func paraGuardar(_ valores: [String: Double]) -> [String: Double] {
        Dictionary(uniqueKeysWithValues: valores.filter { $0.key.hasPrefix(prefijo) && !$0.key.hasPrefix(prefijoRango) && $0.value != 0 }
            .map { (String($0.key.dropFirst(prefijo.count)), $0.value) })
    }

    /// Las dos clases de rango, y lo que llevan delante los `id` de sus deslizadores: después, la parte y el campo.
    public static let rangos = ["luminanceRange", "colorRange"]
    public static let prefijoRango = prefijo + "rango."

    /// Los deslizadores de la parte `k` si es un rango (M5), con los valores de partida de Lightcraft.
    public static func controlesRango(_ clase: String, parte k: Int) -> [ControlInspector] {
        let campos: [(String, String, Double)] = clase == "colorRange" ? [("amplitud", "Amplitud", 50)]
            : clase == "luminanceRange" ? [("desde", "Desde", 60), ("hasta", "Hasta", 100), ("suavidad", "Suavidad", 20)] : []
        return campos.map { campo, nombre, defecto in
            ControlInspector(id: prefijoRango + "\(k).\(campo)", nombre: nombre, esencial: true, min: 0, max: 100, defecto: defecto, paso: 1, decimales: 0,
                             escala: "directa", depende: nil, soloColor: nil)
        }
    }

    /// Lo que llevan delante los `id` de los deslizadores de una máscara.
    public static let prefijo = "mascara."

    /// Los deslizadores que mueven algo en un material, en el orden del motor.
    public static func controles(material: String) throws -> [ControlInspector] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_mask_controls_json(material, &j, $0) }
        return try decodificar([ControlInspector].self, tomar(j))
    }

    /// El primer nombre libre de una clase: «Lineal 1», «Lineal 2»…
    public static func nombreLibre(_ clase: String, entre m: [Mascara]) -> String {
        let usados = Set(m.map(\.nombre))
        return (1...).lazy.map { "\(clase) \($0)" }.first { !usados.contains($0) }!
    }
}

/// Lo que se dibuja de una máscara sobre la foto (T069, M3), en la vista del revelado recortado: de 0 a 1 desde arriba a la
/// izquierda, como la da el motor (`cedar_develop_masks_view_json`).
public struct VistaMascara: Decodable, Equatable, Sendable, Identifiable {
    public struct Asa: Decodable, Equatable, Sendable {
        /// 0, el centro; en un lineal, 1 y 2, su principio y su final; en un radial, 1 a 4, sus lados, y 5, el giro.
        public let asa: Int
        /// `nil` si la perspectiva no le da un sitio.
        public let en: CGPoint?
    }
    public struct Linea: Decodable, Equatable, Sendable {
        public let puntos: [CGPoint]
        /// La del final de un degradado lineal.
        public let final: Bool
    }
    public struct Parte: Decodable, Equatable, Sendable {
        public let asas: [Asa]
        public let lineas: [Linea]
        public func asa(_ n: Int) -> CGPoint? { asas.first { $0.asa == n }?.en }
    }
    public let id: Int64
    public let partes: [Parte]

    public func sitio(_ a: AgarreMascara) -> CGPoint? { a.mascara == id && partes.indices.contains(a.parte) ? partes[a.parte].asa(a.asa) : nil }

    /// La siguiente asa con Tab entre las que se ven, parte a parte; ninguna después de la última (`atras`, antes de la primera).
    /// Desde una que quedó fuera de la foto, la primera.
    public func asaSiguiente(de actual: AgarreMascara, atras: Bool) -> AgarreMascara? {
        let todas = partes.enumerated().flatMap { k, p in
            p.asas.compactMap { a in a.en.map { ($0.x >= 0 && $0.x <= 1 && $0.y >= 0 && $0.y <= 1) } == true ? AgarreMascara(mascara: id, parte: k, asa: a.asa) : nil }
        }
        guard let i = todas.firstIndex(of: actual) else { return atras ? todas.last : todas.first }
        let j = i + (atras ? -1 : 1)
        return todas.indices.contains(j) ? todas[j] : nil
    }

    /// Un paso de las flechas, en la vista: un 0,1 % de su lado largo por cada uno.
    public static func paso(dx: Double, dy: Double, en tamano: CGSize) -> CGVector {
        let p = 0.001 * max(tamano.width, tamano.height)
        return CGVector(dx: dx * p / max(tamano.width, 1), dy: dy * p / max(tamano.height, 1))
    }
}

/// Una línea de la perspectiva guiada (T034) en la vista del revelado recortado, de 0 a 1 desde arriba a la izquierda; un extremo es
/// `nil` si la perspectiva no lo coloca.
public struct LineaPerspectiva: Decodable, Equatable, Sendable {
    public var a: CGPoint?
    public var b: CGPoint?
    public init(a: CGPoint?, b: CGPoint?) { (self.a, self.b) = (a, b) }
    public init(from d: Decoder) throws {
        var c = try d.unkeyedContainer()
        (a, b) = (try c.decode(CGPoint?.self), try c.decode(CGPoint?.self))
    }
    public subscript(extremo: Int) -> CGPoint? {
        get { extremo == 0 ? a : b }
        set { if extremo == 0 { a = newValue } else { b = newValue } }
    }
}

/// Lo que coge un clic en las líneas de la perspectiva: un extremo (0 o 1) o, sin él, la línea.
public struct AgarreLinea: Codable, Equatable, Sendable {
    public let linea: Int
    public let extremo: Int?
    public init(linea: Int, extremo: Int?) { (self.linea, self.extremo) = (linea, extremo) }

    /// El extremo siguiente (o el anterior) entre los de `n` líneas, dando la vuelta.
    public func siguiente(entre n: Int, atras: Bool) -> AgarreLinea {
        let i = linea * 2 + (extremo ?? (atras ? 0 : -1)) + (atras ? -1 : 1), total = max(n, 1) * 2
        let j = (i % total + total) % total
        return AgarreLinea(linea: j / 2, extremo: j % 2)
    }
}

/// Un agarre de una máscara: lo que coge un clic.
public struct AgarreMascara: Codable, Equatable, Sendable {
    public let mascara: Int64
    public let parte: Int
    public let asa: Int
    public init(mascara: Int64, parte: Int, asa: Int) { (self.mascara, self.parte, self.asa) = (mascara, parte, asa) }
}

/// El pincel de las máscaras (T069, M4): lo que se elige en el inspector. Sus deslizadores tienen la forma de los demás, pero sus
/// valores son de la herramienta y no del documento. Los de partida y los rangos son los de Lightcraft (`brush_settings`).
public struct Pincel: Equatable, Sendable {
    /// Lo que llevan delante los `id` de sus deslizadores.
    public static let prefijo = "pincel."
    public static let controles: [ControlInspector] = [
        ("tamano", "Tamaño", 1.0, 16.0), ("borde", "Difuminado", 0, 50), ("flujo", "Flujo", 1, 60), ("densidad", "Densidad", 1, 100),
    ].map { id, nombre, min, defecto in
        ControlInspector(id: prefijo + id, nombre: nombre, esencial: true, min: min, max: 100, defecto: defecto, paso: 1, decimales: 0,
                         escala: "directa", depende: nil, soloColor: nil)
    }

    public var valores = Dictionary(uniqueKeysWithValues: controles.map { ($0.id, $0.defecto) })
    /// Quitar en vez de pintar; ⌥ hace lo contrario mientras se pulsa.
    public var borra = false
    public init() {}

    public func valor(_ id: String) -> Double { valores[Self.prefijo + id] ?? 0 }
    /// El radio, en lados largos de la foto: el tamaño 100 es un cuarto.
    public var radio: Double { valor("tamano") / 400 }
    /// Hasta dónde llega entero, en radios.
    public var duro: Double { 1 - valor("borde") / 100 }
}

extension DocumentoRevelado {
    /// Lo que se dibuja de cada máscara sobre la foto. `ancho` y `alto`, los del original sin orientar, aquí y abajo.
    public func vistaMascaras(ancho: Int, alto: Int) throws -> [VistaMascara] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_masks_view_json(json(), UInt32(clamping: ancho), UInt32(clamping: alto), &j, $0) }
        return try decodificar([VistaMascara].self, tomar(j))
    }

    /// Lo que coge un clic en `p` (de 0 a 1 en la vista), con el lienzo a `lienzo` y `tolerancia` en sus mismas unidades.
    public func agarreMascara(en p: CGPoint, lienzo: CGSize, tolerancia: CGFloat, elegida: Int64?, ancho: Int, alto: Int) throws -> AgarreMascara? {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar {
            cedar_develop_mask_hit_json(json(), UInt32(clamping: ancho), UInt32(clamping: alto), elegida ?? -1, p.x, p.y,
                                        lienzo.width, lienzo.height, tolerancia, &j, $0)
        }
        return try decodificar(AgarreMascara?.self, tomar(j))
    }

    /// Las líneas de la perspectiva guiada (T034), sobre la foto.
    public func vistaLineas(ancho: Int, alto: Int) throws -> [LineaPerspectiva] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_guides_view_json(json(), UInt32(clamping: ancho), UInt32(clamping: alto), &j, $0) }
        return try decodificar([LineaPerspectiva].self, tomar(j))
    }

    /// La línea, o su extremo, que coge un clic en `p` (de 0 a 1 en la vista).
    public func agarreLinea(en p: CGPoint, lienzo: CGSize, tolerancia: CGFloat, ancho: Int, alto: Int) throws -> AgarreLinea? {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar {
            cedar_develop_guide_hit_json(json(), UInt32(clamping: ancho), UInt32(clamping: alto), p.x, p.y, lienzo.width, lienzo.height,
                                         tolerancia, &j, $0)
        }
        return try decodificar(AgarreLinea?.self, tomar(j))
    }

    /// Lo que se hace con ellas, con los puntos en la vista.
    public enum GestoLinea: Equatable, Sendable {
        case dibujar(CGPoint, CGPoint)
        case mover(AgarreLinea, a: CGPoint)
        case quitar(Int)
    }

    /// El documento con una línea más, movida o quitada, y la foto enderezada con ellas. Una más corta que el 2 % de la foto lo deja
    /// como estaba.
    public func conLinea(_ g: GestoLinea, ancho: Int, alto: Int) throws -> DocumentoRevelado {
        let p: [String: Any] = switch g {
        case let .dibujar(a, b): ["dibujar": [[a.x, a.y], [b.x, b.y]]]
        case let .mover(x, a): ["mover": ["linea": x.linea, "extremo": x.extremo ?? 0], "a": [a.x, a.y]]
        case let .quitar(i): ["quitar": i]
        }
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: p), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_guide(json(), UInt32(clamping: ancho), UInt32(clamping: alto), texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Qué hace un arrastre sobre la foto.
    public enum GestoMascara: Equatable, Sendable {
        /// Mueve, estira o gira lo que se cogió.
        case agarre(AgarreMascara)
        /// Dibuja una máscara nueva: la clase (`linear` o `radial`) y su nombre. Con `op` (`add`, `subtract` o `intersect`), otra parte
        /// de la elegida.
        case dibujar(clase: String, nombre: String, op: String? = nil)
    }

    /// El documento con un trazo del pincel por `puntos` de la vista (0–1), en la elegida, en una nueva que se llama `nombre` o, con
    /// `op`, en otra parte de la elegida; y la elegida después. Es el de antes del trazo: cada paso lleva todos sus puntos. `borra`
    /// manda sobre lo que diga el pincel; `une`, en recta desde el final del anterior (⇧ clic).
    public func pintandoMascara(_ puntos: [CGPoint], con x: Pincel, borra: Bool, une: Bool = false, nombre: String, op: String? = nil,
                                elegida: Int64?, ancho: Int, alto: Int) throws -> (documento: DocumentoRevelado, elegida: Int64?) {
        var p: [String: Any] = ["points": puntos.map { [$0.x, $0.y] }, "size": x.radio, "feather": x.valor("borde"), "flow": x.valor("flujo"),
                                "density": x.valor("densidad"), "erase": borra, "connect": une, "name": nombre]
        if let op { p["op"] = op }
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: p), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        var id: Int64 = -1
        try llamar { cedar_develop_mask_paint(json(), UInt32(clamping: ancho), UInt32(clamping: alto), elegida ?? -1, texto, &j, &id, $0) }
        return (DocumentoRevelado(normalizado: tomar(j) ?? ""), id < 0 ? nil : id)
    }

    /// Lo que mide en la vista, en anchos de ella, el radio de un pincel de un lado largo de la foto.
    public func radioPincel(ancho: Int, alto: Int) throws -> Double {
        var r = 0.0
        try llamar { cedar_develop_brush_radius(json(), UInt32(clamping: ancho), UInt32(clamping: alto), &r, $0) }
        return r
    }

    /// El documento después de arrastrar de `desde` a `hasta` (de 0 a 1 en la vista), y la elegida después. Es el de antes del
    /// gesto: cada paso se calcula desde él. `alt` y `mayusculas`, como en Lightcraft; `fino`, un paso de las flechas.
    public func arrastrandoMascara(_ g: GestoMascara, desde: CGPoint, hasta: CGPoint, alt: Bool = false, mayusculas: Bool = false, fino: Bool = false,
                                   elegida: Int64?, ancho: Int, alto: Int) throws -> (documento: DocumentoRevelado, elegida: Int64?) {
        var p: [String: Any] = ["desde": [desde.x, desde.y], "hasta": [hasta.x, hasta.y], "alt": alt, "mayusculas": mayusculas, "fino": fino]
        switch g {
        case let .agarre(a): p["agarre"] = ["mascara": a.mascara, "parte": a.parte, "asa": a.asa]
        case let .dibujar(clase, nombre, op): p["dibujar"] = ["kind": clase, "name": nombre].merging(op.map { ["op": $0] } ?? [:]) { a, _ in a }
        }
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: p), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        var id: Int64 = -1
        try llamar { cedar_develop_mask_drag(json(), UInt32(clamping: ancho), UInt32(clamping: alto), elegida ?? -1, texto, &j, &id, $0) }
        return (DocumentoRevelado(normalizado: tomar(j) ?? ""), id < 0 ? nil : id)
    }

    /// Las máscaras del documento, en su orden.
    public func mascaras() throws -> [Mascara] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_masks_json(json(), &j, $0) }
        return try decodificar([Mascara].self, tomar(j))
    }

    /// El documento con una orden de máscaras de Lightcraft (`mask.add`, `mask.adjust`…) y la elegida después. `elegida` es
    /// la de antes: a ella va la orden si `parametros` no dice cuál. `ancho` y `alto`, los del original sin orientar.
    public func enmascarando(_ orden: String, _ parametros: String = "{}", elegida: Int64?, ancho: Int, alto: Int) throws
        -> (documento: DocumentoRevelado, elegida: Int64?) {
        var j: UnsafeMutablePointer<CChar>? = nil
        var id: Int64 = -1
        try llamar {
            cedar_develop_mask(json(), UInt32(clamping: ancho), UInt32(clamping: alto), elegida ?? -1, orden, parametros, &j, &id, $0)
        }
        return (DocumentoRevelado(normalizado: tomar(j) ?? ""), id < 0 ? nil : id)
    }

    /// El documento con un deslizador de la máscara `mascara` en `valor` (`id`, el del control: `mascara.exposure`).
    public func fijandoEnMascara(_ id: String, _ valor: Double, mascara: Int64, ancho: Int, alto: Int) throws -> DocumentoRevelado {
        if id.hasPrefix(Mascara.prefijoRango) {
            let p = id.dropFirst(Mascara.prefijoRango.count).split(separator: ".", maxSplits: 1)
            guard p.count == 2, let k = UInt32(p[0]) else { throw CedarError(codigo: 5, mensaje: "«\(id)» no es de un rango") }
            var j: UnsafeMutablePointer<CChar>? = nil
            try llamar { cedar_develop_mask_range(json(), mascara, k, String(p[1]), valor, &j, $0) }
            return DocumentoRevelado(normalizado: tomar(j) ?? "")
        }
        let p: [String: Any] = ["id": mascara, "values": [String(id.dropFirst(Mascara.prefijo.count)): valor]]
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: p), as: UTF8.self)
        return try enmascarando("mask.adjust", texto, elegida: mascara, ancho: ancho, alto: alto).documento
    }
}

/// Con qué se ve dónde llega una máscara (T071): los de Lightcraft, en el orden del motor.
public enum ColorMascara: Int, CaseIterable, Sendable, Identifiable {
    case rojo, verde, azul, amarillo, blanco

    public var id: Int { rawValue }
    public var nombre: String { ["Rojo", "Verde", "Azul", "Amarillo", "Blanco"][rawValue] }
}

/// Unos ajustes de máscara guardados para otras (T071, DT141): los que no están a cero, con los nombres del motor (`exposure`…).
public struct AjustesMascara: Decodable, Equatable, Sendable, Identifiable, EnCarpeta {
    public let id: Int64
    public let nombre: String
    public let ajustes: [String: Double]
    /// La carpeta en que salen: la del paquete de Lightroom del que vienen (DT144).
    public let carpeta: String?

    enum CodingKeys: String, CodingKey { case id, nombre = "name", ajustes = "adjust", carpeta = "folder" }

    /// Si son los que lleva una máscara. El tono del tinte sin su saturación no hace nada: no cuenta.
    public func son(_ otros: [String: Double]) -> Bool {
        func limpios(_ a: [String: Double]) -> [String: Double] {
            a.filter { $0.value != 0 && !($0.key == "color_hue" && (a["color_sat"] ?? 0) == 0) }
        }
        let (a, b) = (limpios(ajustes), limpios(otros))
        return a.count == b.count && a.allSatisfy { k, x in b[k].map { abs($0 - x) < 1e-6 } ?? false }
    }
}
