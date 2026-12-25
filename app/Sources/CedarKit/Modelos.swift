import CCedarBridge
import Foundation

/// Un error del motor, con su código estable (`CEDAR_ERR_*`) y el mensaje en español que da el propio motor.
public struct CedarError: Error, Equatable, Sendable, CustomStringConvertible {
    public enum Tipo: Int32, Sendable {
        case io = 1, formatoNoAdmitido, decodificacion, perfilNoAdmitido, edicionNoValida, cancelado,
             sobrescribiriaOriginal, codificacion, biblioteca, argumentoNoValido, bibliotecaDanada, interno = 99
    }
    public let codigo: Int32
    public let mensaje: String
    public var tipo: Tipo { Tipo(rawValue: codigo) ?? .interno }
    /// Lo que se enseña: el mensaje sin el tipo de error con que lo abre el motor cuando no dice nada a quien edita (T023). El
    /// tipo sigue en `codigo`.
    public var description: String {
        let tipo = switch self.tipo {
        case .edicionNoValida: "documento de edición no válido: "
        case .biblioteca: "error de la biblioteca: "
        default: ""
        }
        return mensaje.hasPrefix(tipo) ? String(mensaje.dropFirst(tipo.count)) : mensaje
    }
    public init(codigo: Int32, mensaje: String) { self.codigo = codigo; self.mensaje = mensaje }
}

/// Un error como frase, para cuando va solo (en una hoja o en un aviso) y no detrás de «No se guardó: ».
public func frase(_ e: any Error) -> String {
    let s = "\(e)"
    return s.prefix(1).uppercased() + s.dropFirst()
}

/// Lo que el motor revela: un documento de edición de cualquier esquema, en el JSON del motor.
public protocol DocumentoMotor: Sendable {
    func json() -> String
}

/// El documento de edición del proceso 1 (0.1, esquema 1), espejo del JSON del motor
/// (`engine/crates/cedar-engine/src/edit.rs`). Se guarda entero en cada paso de deshacer (DT008).
public struct DocumentoEdicion: Codable, Equatable, Sendable, DocumentoMotor {
    public var schema: Int = 1
    public var ops: [Operacion]

    public struct Operacion: Codable, Equatable, Sendable {
        public var id: String
        public var kind: String
        public var params: [String: Double]
        public var version: Int = 1
        public var enabled: Bool = true
    }

    public static let neutro = DocumentoEdicion(ops: [
        Operacion(id: "exposure", kind: "exposure", params: ["ev": 0]),
        Operacion(id: "contrast", kind: "contrast", params: ["amount": 0]),
    ])
    public static let rangoEV: ClosedRange<Double> = -5...5
    public static let rangoContraste: ClosedRange<Double> = -100...100

    public var exposicion: Double {
        get { valor("exposure", "ev") }
        set { fijar("exposure", "ev", newValue) }
    }
    public var contraste: Double {
        get { valor("contrast", "amount") }
        set { fijar("contrast", "amount", newValue) }
    }
    public var esNeutro: Bool { exposicion == 0 && contraste == 0 }

    private func valor(_ kind: String, _ p: String) -> Double { ops.first { $0.kind == kind }?.params[p] ?? 0 }
    private mutating func fijar(_ kind: String, _ p: String, _ v: Double) {
        if let i = ops.firstIndex(where: { $0.kind == kind }) { ops[i].params[p] = v }
    }

    public func json() -> String {
        let e = JSONEncoder()
        e.outputFormatting = [.sortedKeys]
        return String(decoding: try! e.encode(self), as: UTF8.self)
    }
}

/// El documento del proceso 2 (esquema 2: interpretación del material + revelado de Lightcraft, DT020). Lo valida y lo
/// cambia el motor, control a control por su id: Swift no replica su estructura, así que no puede desviarse de ella.
public struct DocumentoRevelado: Equatable, Sendable, DocumentoMotor {
    /// El JSON normalizado por el motor.
    public let texto: String

    /// Valida un JSON con el motor (un documento de esquema 1 no es un revelado).
    public init(json: String) throws {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_edit_normalize(json, &j, $0) }
        let t = tomar(j) ?? ""
        guard Documento.esquema(t) == 2 else {
            throw CedarError(codigo: 5, mensaje: "Un documento del proceso 1 (esquema 1) no es un revelado")
        }
        texto = t
    }

    init(normalizado: String) { texto = normalizado }

    /// El revelado neutro: material digital y todos los controles en su valor por defecto.
    public static func neutro() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_default_json(&j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El valor de un control (`light.exposure`…).
    public func valor(_ control: String) throws -> Double {
        var v = 0.0
        try llamar { cedar_edit_get(texto, control, &v, $0) }
        return v
    }

    /// Los valores de varios controles con una sola lectura del documento (B4): el del documento y el que enseña el
    /// inspector, en el orden de `controles`. Lo mismo que `valor` y `ControlInspector.enseñado` uno a uno.
    public func valores(_ controles: [String]) throws -> (documento: [Double], enseñado: [Double]) {
        var doc = [Double](repeating: .nan, count: controles.count)
        var ens = [Double](repeating: .nan, count: controles.count)
        let lista = String(decoding: try JSONEncoder().encode(controles), as: UTF8.self)
        try doc.withUnsafeMutableBufferPointer { d in
            try ens.withUnsafeMutableBufferPointer { e in
                try llamar { cedar_edit_get_many(texto, lista, d.baseAddress, e.baseAddress, controles.count, $0) }
            }
        }
        return (doc, ens)
    }

    /// El documento con un control cambiado. Un id desconocido o un valor fuera de su rango es un error.
    public func fijando(_ control: String, _ valor: Double) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_edit_set(texto, control, valor, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento con otro material (`digital`, `negative_bw`, `negative_colour`, `positive_colour`): la conversión de los autores, sin
    /// medir; el perfil asignado se conserva y el revelado no cambia (DT022, DT025). Un material desconocido es un error.
    public func conMaterial(_ material: String) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_material(texto, material, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento con un perfil **asignado** al original (I12, DT025): sus números se leen como si fueran de ese
    /// espacio, sin cambiarlos; `nil` vuelve al del fichero. Quita las medidas del negativo y del velo, que se hicieron con
    /// la lectura anterior.
    public func asignando(_ espacio: EspacioColor?) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_assigned_space(texto, espacio?.rawValue, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El perfil asignado al original, o `nil` si se lee con el del fichero.
    public var asignado: EspacioColor? {
        interpretacion?.asignado.flatMap(EspacioColor.init(rawValue:))
    }

    /// El revelado por defecto con la misma interpretación (material, medidas, modo, perfil asignado): «Restablecer».
    public func sinRevelado() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_neutral_develop(texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El mismo revelado con el proceso de las fotos nuevas (T094): los controles se quedan donde están y la foto puede cambiar.
    public func conProcesoActual() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_current_process(texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// La conversión del negativo en «Avanzado» o «Simple» (I13.1). En un documento sin conversión, error.
    public func conAvanzado(_ on: Bool) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_negative_advanced(texto, on, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El tono de la conversión del negativo (I13.2, D7: un id de `TonoNegativo.lista()`; actúa en «Avanzada»). El del
    /// preset se guarda vacío. Sin conversión o un tono desconocido, error.
    public func conTono(_ id: String) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_negative_tone(texto, id, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Una elección de la conversión de un negativo color (B1): `clave` `preset`, `look` o `wb`, e `id` uno de
    /// `ListasNegativoColor`. El aspecto del preset y el balance «como se escaneó» se guardan vacíos. Sin conversión, en
    /// un negativo B/N o con un id desconocido, error.
    public func conEleccionNegativo(_ clave: String, _ id: String) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_negative_choice(texto, clave, id, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento sin el punto gris elegido con el cuentagotas (B1). Sin conversión, error.
    public func sinGrisElegido() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_without_negative_gray(texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento sin el retoque `i` (el de `SesionMotor.retoques`), o sin ninguno si es `nil` (0.5, DT085).
    public func sinRetoque(_ i: Int?) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_without_retouch(texto, Int32(i ?? -1), &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento sin la base elegida con el cuentagotas: vuelve a la medida (D7). Sin conversión, error.
    public func sinBaseElegida() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_without_negative_base(texto, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Las elecciones de la conversión avanzada (D7): el tono con que convierte (el elegido o el del preset) y la base
    /// elegida (sRGB lineal); `nil` sin conversión o sin elegir.
    public var eleccionesNegativo: EleccionesNegativo? {
        var j: UnsafeMutablePointer<CChar>? = nil
        guard (try? llamar({ cedar_develop_negative_choices_json(texto, &j, $0) })) != nil else { return nil }
        return try? decodificar(EleccionesNegativo.self, tomar(j))
    }

    /// El documento con otro perfil (`lc.vivid`…, los de la sección «perfil» del inspector), con la misma intensidad
    /// (I13.2). Uno que no está en la lista es un error.
    public func conPerfil(_ id: String) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_profile(texto, id, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El tratamiento en blanco y negro o en color (I13.2). En un negativo B/N, error: su positivo ya es gris.
    public func conBlancoYNegro(_ bn: Bool) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_bw(texto, bn, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Pega en este documento los grupos `grupos` (ids de `GrupoAjustes`) de `origen` (I13.2, D3): lo de esos grupos,
    /// como en `origen`; lo demás, como estaba. Con «negative» y materiales distintos, la conversión no viaja y
    /// `conversionSinPegar` lo dice.
    public func pegando(_ origen: DocumentoRevelado, grupos: [String]) throws -> Pegado {
        let lista = String(decoding: try JSONEncoder().encode(grupos), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        var sin = false
        try llamar { cedar_develop_paste(texto, origen.texto, lista, &j, &sin, $0) }
        return Pegado(documento: DocumentoRevelado(normalizado: tomar(j) ?? ""), conversionSinPegar: sin)
    }

    /// Como `pegando`, al `cantidad` por ciento (0–200): una receta propia con su cantidad (I13.4, X9, DT043). Al 100 %, lo
    /// mismo que pegar; al 0 %, este documento; en medio, la composición de Lightcraft, y la conversión desde el 50 %.
    public func pegando(_ origen: DocumentoRevelado, grupos: [String], cantidad: Double) throws -> Pegado {
        let lista = String(decoding: try JSONEncoder().encode(grupos), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        var sin = false
        try llamar { cedar_develop_paste_at(texto, origen.texto, lista, cantidad, &j, &sin, $0) }
        return Pegado(documento: DocumentoRevelado(normalizado: tomar(j) ?? ""), conversionSinPegar: sin)
    }

    /// El documento con un preset de fábrica de Lightcraft (`lc.…`, de `Presets`) al `cantidad` por ciento (0–200),
    /// compuesto sobre este revelado como en Lightcraft (I13.2, D4, DT032). Un id desconocido o una cantidad fuera de 0–200
    /// es un error.
    public func conPreset(_ id: String, cantidad: Double) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_preset(texto, id, cantidad, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El documento con una orden de recorte de Lightcraft (I13.5, G1, DT044): `orden` es `crop.set`, `crop.drag`,
    /// `crop.box`, `crop.straighten`, `crop.aspect`, `crop.rotateAspect`, `crop.reset`, `photo.rotateLeft`,
    /// `photo.rotateRight`, `photo.flipHorizontal` o `photo.flipVertical`, y `parametros`, los suyos en JSON (los de
    /// Lightcraft); `ancho` y `alto`, los del original sin orientar. Unos parámetros que Lightcraft rechazaría, error.
    public func recortando(_ orden: String, _ parametros: String = "{}", ancho: Int, alto: Int) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop(texto, UInt32(clamping: ancho), UInt32(clamping: alto), orden, parametros, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El perfil y el tratamiento, como los ve el motor (I13.2).
    public func aspecto() throws -> Aspecto {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_look_json(texto, &j, $0) }
        return try decodificar(Aspecto.self, tomar(j))
    }

    /// Si la conversión del negativo está en «Avanzado».
    public var avanzado: Bool {
        interpretacion?.avanzado ?? false
    }

    /// El material del documento (`digital`, `negative_bw`, `negative_colour`, `positive_colour`).
    public var material: String {
        interpretacion?.material ?? "digital"
    }

    private struct Interpretacion: Decodable {
        let material: String
        let asignado: String?
        let avanzado: Bool
    }

    /// Se la dice el motor, que ya tiene leído el documento: con muchos trazos de pincel, leerlo aquí para sacar una palabra
    /// costaba varios milisegundos, y se pide varias veces por paso (T071).
    private var interpretacion: Interpretacion? {
        var j: UnsafeMutablePointer<CChar>? = nil
        guard (try? llamar { cedar_develop_interpretation_json(texto, &j, $0) }) != nil else { return nil }
        return try? decodificar(Interpretacion.self, tomar(j))
    }

    public func json() -> String { texto }
}

/// Un documento guardado, del esquema que sea.
public enum Documento: Equatable, Sendable, DocumentoMotor {
    case proceso1(DocumentoEdicion)
    case proceso2(DocumentoRevelado)

    public init(json: String) throws {
        switch Documento.esquema(json) {
        case 1: self = .proceso1(try decodificar(DocumentoEdicion.self, json))
        case 2: self = .proceso2(try DocumentoRevelado(json: json))
        case let e: throw CedarError(codigo: 5, mensaje: "Documento de esquema \(e.map(String.init) ?? "desconocido")")
        }
    }

    /// Para los avisos: qué proceso es.
    public var etiqueta: String {
        switch self {
        case .proceso1: "0.1 (exposición y contraste)"
        case .proceso2: "el revelado de 0.2"
        }
    }

    static func esquema(_ json: String) -> Int? {
        (try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])?["schema"] as? Int
    }

    public func json() -> String {
        switch self {
        case let .proceso1(d): d.json()
        case let .proceso2(d): d.json()
        }
    }
}

/// Un control del revelado, tal como lo describe el motor (`cedar_develop_controls_json`).
public struct ControlRevelado: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let label: String
    public let section: String
    public let min: Double
    public let max: Double
    public let `default`: Double
    public let step: Double
    public let decimals: Int
    /// El material en que vale: `nil`, en todos; `negative`, en los dos negativos (su conversión); `negative_colour`, sólo
    /// en un negativo color (temperatura, tinte y saturación de la conversión: el positivo de un B/N es gris).
    public let material: String?

    /// Todos los controles del revelado, en el orden del motor.
    public static func todos() throws -> [ControlRevelado] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_controls_json(&j, $0) }
        return try decodificar([ControlRevelado].self, tomar(j))
    }
}

/// Una sección del inspector del revelado (I13.1), tal como la da el motor (`cedar_develop_inspector_json`).
public struct SeccionInspector: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let titulo: String
    /// Va con «Material e interpretación», arriba, y no con el revelado.
    public let interpretacion: Bool
    public let controles: [ControlInspector]
    /// Sólo en la sección «perfil»: los perfiles, en el orden de Lightcraft (el primero, el de por defecto).
    public let perfiles: [PerfilCreativo]?
    /// Sólo en la sección «perfil»: si se ofrece el tratamiento (no en un negativo B/N, que ya es gris).
    public let tratamiento: Bool?
    /// Sólo en «Geometría» (I13.5, G4): sus deslizadores van por la frontera del recorte (`develop.set` con el tamaño de la
    /// foto), porque con «Restringir al recorte» lo reencajan.
    public let porElRecorte: Bool?
    /// Sólo en «Geometría»: los modos de la perspectiva automática, en el orden del menú de Lightcraft.
    public let perspectiva: [ModoPerspectiva]?

    /// Las secciones que se enseñan con un material, en el orden de la tubería. El motor decide qué entra y por qué.
    public static func de(material: String) throws -> [SeccionInspector] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_inspector_json(material, &j, $0) }
        return try decodificar([SeccionInspector].self, tomar(j))
    }
}

/// Un modo de la perspectiva automática (`geometry.upright`, I13.5, G4): `off`, `auto`, `level`, `vertical`, `full`.
public struct ModoPerspectiva: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nombre: String
}

/// Un perfil de Lightcraft (I13.2): un aspecto debajo de los deslizadores.
public struct PerfilCreativo: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nombre: String
    public let grupo: String
}

/// El perfil y el tratamiento de un documento, como los ve el motor (`cedar_develop_look_json`).
public struct Aspecto: Decodable, Equatable, Sendable {
    public let perfil: String
    public let intensidad: Double
    /// El interruptor de blanco y negro.
    public let tratamientoBn: Bool
    /// Si se revela en blanco y negro (por el interruptor o por el perfil).
    public let bn: Bool
    /// Lo pone en blanco y negro el perfil: el interruptor no lo quita.
    public let bnPorPerfil: Bool
    /// La mezcla B/N que se revela está a cero: en blanco y negro, lo «sólo en color» no se ve.
    public let mezclaBnNeutra: Bool
    /// Con el proceso de esta foto, el mezclador de color llega al blanco y negro a través de la mezcla (hasta el 19; T094).
    public let mezcladorEnBn: Bool
    /// La foto se reveló con un proceso anterior al de las nuevas (T094).
    public let procesoDeAntes: Bool

    /// Por qué un control no actúa en blanco y negro en esta foto, o `nil` si actúa o la foto va en color.
    public func motivoEnBn(_ c: ControlInspector) -> String? {
        guard bn else { return nil }
        if !mezcladorEnBn, let m = c.nuncaEnBn { return m }
        return mezclaBnNeutra ? c.soloColor : nil
    }
}

/// Un control del inspector: su nombre, si es esencial (si no, va en «Más») y su rango **tal como se enseña**.
public struct ControlInspector: Decodable, Equatable, Sendable, Identifiable {
    public struct Dependencia: Decodable, Equatable, Sendable {
        public let control: String?
        public let valor: Double?
        public let avanzado: Bool?
        /// Sólo actúa con un perfil que no sea el de por defecto.
        public let perfil: Bool?
        /// Sólo actúa en blanco y negro.
        public let bn: Bool?
        public let motivo: String
    }

    public let id: String
    public let nombre: String
    public let esencial: Bool
    public let min: Double
    public let max: Double
    public let defecto: Double
    public let paso: Double
    public let decimales: Int
    /// `directa`, `temperatura_relativa` o `matiz_relativo`: cómo pasa el valor del documento a lo que se enseña.
    public let escala: String
    public let depende: Dependencia?
    /// En blanco y negro sólo se ve a través de la mezcla B/N: con ella a cero, no actúa (el motivo).
    public let soloColor: String?
    /// En blanco y negro no actúa nunca con el proceso de las fotos nuevas (el motivo; T094).
    public var nuncaEnBn: String?
    /// Si arrastrarlo con ⌥ enseña lo que mira (T088): lo que se quema, lo que se pierde, dónde enfoca.
    public var vista: Bool?

    /// Lo que se enseña, desde el valor del documento.
    public func enseñado(_ documento: Double) throws -> Double {
        if escala == "directa" { return documento }
        var v = 0.0
        try llamar { cedar_inspector_shown_value(id, documento, &v, $0) }
        return v
    }

    /// El valor del documento, desde lo que se enseña.
    public func delDocumento(_ enseñado: Double) throws -> Double {
        if escala == "directa" { return enseñado }
        var v = 0.0
        try llamar { cedar_inspector_document_value(id, enseñado, &v, $0) }
        return v
    }

    /// El texto del valor que se enseña, con sus decimales y la coma española.
    /// El valor enseñado más cercano a `v` en la rejilla de `paso` desde `min`, dentro del rango: lo que hacía el `step:` del
    /// deslizador, sin sus marcas (T020: NSSlider rehacía una marca por paso en cada maquetado, cientos por control, y
    /// cambiar de foto paraba el hilo principal segundos). Sin número, el valor por defecto.
    public func cuantizar(_ v: Double) -> Double {
        guard !v.isNaN else { return defecto }
        guard paso > 0 else { return Swift.min(Swift.max(v, min), max) }
        let k = ((Swift.min(Swift.max(v, min), max) - min) / paso).rounded()
        return Swift.min(Swift.max(min + k * paso, min), max)
    }

    public func texto(_ enseñado: Double) -> String {
        let f = NumberFormatter()
        f.locale = Locale(identifier: "es_ES")
        f.minimumFractionDigits = decimales
        f.maximumFractionDigits = decimales
        let s = f.string(from: NSNumber(value: enseñado)) ?? "\(enseñado)"
        return (min < 0 && enseñado > 0) ? "+" + s : s
    }
}

/// Lo que el motor sabe de una imagen abierta.
public struct InfoImagen: Codable, Equatable, Sendable {
    public let path: String?
    public let format: String
    public let width: Int
    public let height: Int
    public let channels: Int
    public let bits: Int
    public let sha256: String
    public let file_bytes: Int
    public let color_source: String
    public let profile: String
    public let trc: String
    public let notes: [String]
    public let engine: String

    /// El origen del color para la interfaz (DT004, DT015).
    public var origenColor: String {
        switch color_source {
        case "embedded": return "Perfil incrustado"
        case "declared-srgb": return "sRGB declarado por el fichero"
        case "assumed-srgb": return "Sin perfil: sRGB asignado"
        case "assumed-gray-srgb-trc": return "Sin perfil: curva sRGB asignada al gris"
        case "camera-raw": return "De los números del sensor"
        default: return color_source
        }
    }
    public var colorAsignado: Bool { color_source.hasPrefix("assumed") }
    /// Un RAW de cámara (T067): no trae perfil ni se le puede asignar.
    public var esRaw: Bool { color_source == "camera-raw" }
}

public struct Recorte: Codable, Equatable, Sendable {
    public let source_high: Int
    public let source_low: Int
    public let process_high: Int
    public let process_low: Int
}

public struct Histograma: Codable, Equatable, Sendable {
    public let channels: Int
    public let pixels: Int
    public let rgb: [[Int]]
    public let luma: [Int]
    public let luma_pixels: Int
    public let clip: [Recorte]

    /// Fracción de píxeles con algún canal recortado, por origen. Cuenta por canal (lo que da el motor) y toma el máximo:
    /// una cota inferior de los píxeles afectados, nunca una suma que cuente dos veces el mismo píxel.
    public var recorteOriginal: (luces: Double, sombras: Double) {
        let n = Double(max(pixels, 1))
        return (Double(clip.map(\.source_high).max() ?? 0) / n, Double(clip.map(\.source_low).max() ?? 0) / n)
    }
    public var recorteRevelado: (luces: Double, sombras: Double) {
        let n = Double(max(pixels, 1))
        return (Double(clip.map(\.process_high).max() ?? 0) / n, Double(clip.map(\.process_low).max() ?? 0) / n)
    }
}

public struct InformeExportacion: Codable, Equatable, Sendable {
    public let path: String
    public let bytes: Int
    public let sha256: String
    public let width: Int
    public let height: Int
    public let bits: Int
    public let source_unchanged: Bool
    /// El perfil con que salió (proceso 1: el de la imagen; proceso 2: el espacio de exportación, DT021).
    public let profile: String?
    /// Los metadatos del original que lleva (I12, con los nombres de Lightcraft: `make`, `gps`, `resolution`…); `nil` en
    /// informes de antes de I12.
    public let metadata: [String]?
    /// Lo que no se pudo conservar del original, y por qué.
    public let metadata_notes: [String]?
}

/// El escaneo maestro de un fotograma: el fichero original y lo que se sabe de su adquisición (§26.4).
public struct Original: Codable, Equatable, Sendable, Hashable {
    public let id: Int64
    public let path: String
    public let file_bytes: Int
    public let sha256: String
    public let width: Int
    public let height: Int
    public let channels: Int
    public let bits: Int
    public let format: String
    public let color_source: String
    public let added_at: Int64
    public let scanner: String?
    public let resolution_dpi: Int?
    public let scan_mode: String?
    public let scanned_at: Int64?
}

/// Un fotograma de la biblioteca (§26.3): su original, su carrete y número si los tiene, y cuántas versiones tiene. Se
/// llama `Foto` porque es lo que la app enseña; su `id` es el del fotograma.
public struct Foto: Codable, Equatable, Sendable, Identifiable, Hashable {
    public let id: Int64
    public let roll_id: Int64?
    public let number: Int64?
    public let current_version: Int64?
    public let versions: Int
    public let notes: String?
    /// Lo que se decidió de ella al elegir (T078).
    public let flag: Marca
    public let rating: Int
    /// Lo que se ha escrito a mano de ella (T018); se lee con `escrito`.
    public let info: DatosFoto?
    public let photo: Original
    public var has_edit: Bool { versions > 0 }
    public var path: String { photo.path }
    public var width: Int { photo.width }
    public var height: Int { photo.height }
    public var bits: Int { photo.bits }
    public var channels: Int { photo.channels }
    public var format: String { photo.format }
    public var color_source: String { photo.color_source }
    public var nombre: String { (photo.path as NSString).lastPathComponent }
}

/// Un carrete (§26.2).
public struct Carrete: Codable, Equatable, Sendable, Identifiable, Hashable {
    public let id: Int64
    public let name: String
    public let manufacturer: String?
    public let emulsion: String?
    public let iso_nominal: Int?
    public let iso_exposed: Int?
    public let process: String?
    public let shot_date: String?
    public let notes: String?
    public let created_at: Int64
    public let frames: Int
}

/// Los datos de un carrete que escribe el fotógrafo; sólo el nombre es obligatorio.
public struct DatosCarrete: Codable, Equatable, Sendable {
    public var name: String
    public var manufacturer: String?
    public var emulsion: String?
    public var iso_nominal: Int?
    public var iso_exposed: Int?
    public var process: String?
    public var shot_date: String?
    public var notes: String?
    public init(name: String, manufacturer: String? = nil, emulsion: String? = nil, iso_nominal: Int? = nil,
                iso_exposed: Int? = nil, process: String? = nil, shot_date: String? = nil, notes: String? = nil) {
        self.name = name; self.manufacturer = manufacturer; self.emulsion = emulsion; self.iso_nominal = iso_nominal
        self.iso_exposed = iso_exposed; self.process = process; self.shot_date = shot_date; self.notes = notes
    }
}

/// Una versión (interpretación) de un fotograma (§26.7).
public struct VersionFoto: Codable, Equatable, Sendable, Identifiable, Hashable {
    public let id: Int64
    public let frame_id: Int64
    public let name: String
    public let created_at: Int64
    public let updated_at: Int64
    public let current: Bool
    /// Si sigue la interpretación compartida de su carrete (A4, DT023); si no, es una excepción con la suya.
    public let follows_roll: Bool
}

public enum FormatoExportacion: Sendable, Equatable {
    case tiff8, tiff16, jpeg(calidad: Int)
}

/// El tamaño de salida de una exportación (I13.4, X1): los ocho modos de Lightcraft, «no ampliar» y el tope de 512 MP, que
/// aplica el motor. En JSON, los nombres de Lightcraft.
public struct TamañoSalida: Codable, Equatable, Hashable, Sendable {
    public enum Modo: String, Codable, Sendable, CaseIterable {
        case ladoLargo = "longEdge", ladoCorto = "shortEdge", ancho = "width", alto = "height"
        case anchoYAlto = "widthHeight", dimensiones = "dimensions", megapixeles = "megapixels", porcentaje = "percent"
    }
    public var modo: Modo
    public var valor: Double
    /// La segunda medida de «ancho y alto» y «dimensiones».
    public var alto: Int
    public var noAmpliar: Bool

    public init(modo: Modo = .ladoLargo, valor: Double = 2048, alto: Int = 2048, noAmpliar: Bool = true) {
        self.modo = modo; self.valor = valor; self.alto = alto; self.noAmpliar = noAmpliar
    }

    enum CodingKeys: String, CodingKey {
        case modo = "mode", valor = "value", alto = "height", noAmpliar = "dontEnlarge"
    }
}

/// Para qué se enfoca la salida (I13.4, X2), y cuánto: los de Lightcraft.
public enum EnfoqueSalida: String, Codable, Sendable, CaseIterable {
    case ninguno = "none", pantalla = "screen", papelMate = "matte", papelBrillo = "glossy"
}
public enum CantidadEnfoque: String, Codable, Sendable, CaseIterable {
    case bajo = "low", estandar = "standard", alto = "high"
}

/// Qué metadatos del original van en la exportación (I13.4, X3): las cuatro políticas de Lightcraft.
public enum PoliticaMetadatos: String, Codable, Sendable, CaseIterable {
    case todo = "all", todoMenosCamara = "allExceptCamera", soloCopyright = "copyright", nada = "none"
}

/// Las opciones de salida de una exportación, además del formato y del espacio (I13.4). Las de por defecto (a resolución
/// completa, sin enfocar y con todos los metadatos) son la exportación de antes.
public struct OpcionesSalida: Codable, Equatable, Hashable, Sendable {
    public var tamaño: TamañoSalida?
    public var enfoque: EnfoqueSalida
    public var cantidad: CantidadEnfoque
    public var metadatos: PoliticaMetadatos
    /// Quitar la ubicación (GPS, sububicación, ciudad, provincia y país) con cualquier política.
    public var quitarUbicacion: Bool

    public init(tamaño: TamañoSalida? = nil, enfoque: EnfoqueSalida = .ninguno, cantidad: CantidadEnfoque = .estandar,
                metadatos: PoliticaMetadatos = .todo, quitarUbicacion: Bool = false) {
        self.tamaño = tamaño; self.enfoque = enfoque; self.cantidad = cantidad
        self.metadatos = metadatos; self.quitarUbicacion = quitarUbicacion
    }

    enum CodingKeys: String, CodingKey {
        case tamaño = "resize", enfoque = "sharpen", cantidad = "sharpenAmount"
        case metadatos = "metadata", quitarUbicacion = "removeLocation"
    }
}

/// Lo que la sesión dice de la GPU (I13.6, F2): las vistas que hizo y por qué la última salió de la CPU, si salió.
public struct EstadoGPU: Codable, Equatable, Sendable {
    public let gpu_renders: Int
    public let gpu_fallback: String?
    /// Revelados del proceso 2 de la sesión hasta ahora (vistas, histogramas sin vista, exportaciones): entre dos vistas
    /// seguidas, más de uno dice que el motor reveló otra cosa a la vez (I13.6, T036).
    public let develop_renders: Int?
    /// Lo que tardó cada etapa de la última vista del proceso 2 (T036).
    public let last_view_ms: TiemposVista?
    public init(gpu_renders: Int, gpu_fallback: String?, develop_renders: Int? = nil, last_view_ms: TiemposVista? = nil) {
        self.gpu_renders = gpu_renders
        self.gpu_fallback = gpu_fallback
        self.develop_renders = develop_renders
        self.last_view_ms = last_view_ms
    }
}

/// Las etapas de una vista del proceso 2 en el motor, en milisegundos (T036): el revelado de Lightcraft, el paso al búfer
/// de la vista, el histograma, la marca de recorte y el total.
public struct TiemposVista: Codable, Equatable, Sendable {
    public let render: Double
    public let convert: Double
    public let histogram: Double
    public let overlay: Double
    public let total: Double
}

public struct Contadores: Codable, Equatable, Sendable {
    public let proxy: Int
    public let source_counts: Int
    public let tone_lut: Int
    public let apply: Int
}

/// Uno de los cinco espacios de color estándar (I12): se asigna al original o se convierte a él al exportar. Sus ids son
/// los del motor (`cedar_color_spaces_json`).
public enum EspacioColor: String, Sendable, CaseIterable {
    case srgb
    case displayP3 = "display_p3"
    case adobeRGB = "adobe_rgb"
    case proPhoto = "prophoto"
    case rec2020

    /// Los espacios tal como los da el motor (id y nombre), en su orden.
    public static func delMotor() throws -> [(id: String, nombre: String)] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_color_spaces_json(&j, $0) }
        struct E: Decodable { let id: String; let label: String }
        return try decodificar([E].self, tomar(j)).map { ($0.id, $0.label) }
    }
}

/// El mapa de lo no capturado (I11): qué no está en el original y qué recorta el revelado, un código por píxel.
public struct MapaCaptura: Sendable, Equatable {
    /// Los códigos del motor (`CEDAR_CAPTURE_*`). Un píxel lleva el primero que cumple, en este orden.
    public enum Codigo: UInt8, Sendable, CaseIterable {
        /// Hay información y el revelado no la recorta.
        case capturado = 0
        /// Un canal del original en su máximo: no se capturó.
        case originalAlto = 1
        /// Un canal del original en 0: no se capturó.
        case originalBajo = 2
        /// Un canal de la vista en 255: se recupera con los ajustes.
        case reveladoAlto = 3
        /// Un canal de la vista en 0: se recupera con los ajustes.
        case reveladoBajo = 4
    }

    struct Resumen: Decodable {
        let counts: [Int]
        let outside_working_gamut: Int
    }

    /// Los códigos tal como los declara la cabecera C, en el orden de `Codigo` (para comprobar que coinciden).
    public static let codigosDeLaFrontera: [Int] = [CEDAR_CAPTURE_OK, CEDAR_CAPTURE_SOURCE_HIGH, CEDAR_CAPTURE_SOURCE_LOW,
                                                    CEDAR_CAPTURE_RENDER_HIGH, CEDAR_CAPTURE_RENDER_LOW].map { Int($0) }

    public let ancho: Int
    public let alto: Int
    public let codigos: [UInt8]
    /// Cuántos píxeles de cada código, en el orden de `Codigo`.
    public let cuentas: [Int]
    /// Píxeles del original que, leídos con la interpretación del documento, caen fuera de la gama de trabajo (Rec.2020):
    /// el revelado no conserva su color (I12, DT025).
    public let fueraDeGama: Int

    public func codigo(x: Int, y: Int) -> Codigo? { Codigo(rawValue: codigos[y * ancho + x]) }
    public func cuenta(_ c: Codigo) -> Int { cuentas[Int(c.rawValue)] }
}

/// Lo que deja pegar por grupos: el documento y si la conversión del negativo o la medida del escaneo se quedaron sin pegar (I13.2, D3; T095).
public struct Pegado: Sendable {
    public let documento: DocumentoRevelado
    public let conversionSinPegar: Bool
}

/// Los presets de fábrica de Lightcraft, en su orden, con sus grupos y su nombre en español (I13.2, D4, DT032).
public struct Presets: Decodable, Equatable, Sendable {
    public struct Grupo: Decodable, Identifiable, Equatable, Sendable {
        public let id: String
        public let nombre: String
    }

    public struct Preset: Decodable, Identifiable, Equatable, Sendable {
        public let id: String
        public let nombre: String
        public let grupo: String
    }

    public let grupos: [Grupo]
    public let presets: [Preset]

    /// Los presets de un grupo, en el orden de Lightcraft.
    public func de(_ grupo: String) -> [Preset] { presets.filter { $0.grupo == grupo } }

    public static func lista() throws -> Presets {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_presets_json(&j, $0) }
        return try decodificar(Presets.self, tomar(j))
    }
}

/// Una receta de cámara (T050): el preset de fábrica que la aplica a una foto y la ficha de lo que hay que poner en la
/// cámara para que el JPEG se le parezca. `probada` dice si se comparó con un JPEG suyo de la misma toma.
public struct RecetaCamara: Decodable, Identifiable, Equatable, Sendable {
    /// Un ajuste: el menú de la cámara tal como sale en inglés, su nombre en español y su valor.
    public struct Ajuste: Decodable, Identifiable, Equatable, Sendable {
        public let menu: String
        public let nombre: String
        public let valor: String
        public var id: String { menu }
    }

    public let id: String
    public let nombre: String
    public let preset: String
    public let camara: String
    public let resumen: String
    public let probada: Bool
    public let ajustes: [Ajuste]
    public let notas: [String]

    public static func lista() throws -> [RecetaCamara] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_camera_recipes_json(&j, $0) }
        return try decodificar([RecetaCamara].self, tomar(j))
    }
}

/// Una proporción de recorte con nombre (las del panel de Lightcraft, en su orden; I13.5, G1): `id` es lo que se pasa como
/// `aspect` a `crop.aspect`.
public struct ProporcionRecorte: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nombre: String
    /// El apartado del menú; vacío, suelta arriba.
    public let grupo: String

    public static func lista() throws -> [ProporcionRecorte] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop_aspects_json(&j, $0) }
        return try decodificar([ProporcionRecorte].self, tomar(j))
    }
}

/// Lo que la herramienta de recorte dibuja sobre su vista (la foto entera sin recortar; I13.5, G3, DT046).
public struct VistaRecorte: Decodable, Equatable, Sendable {
    /// Las esquinas del recorte, de 0 a 1 desde arriba a la izquierda de la vista, en el orden de las asas de Lightcraft:
    /// arriba a la izquierda, arriba a la derecha, abajo a la derecha y abajo a la izquierda del recorte.
    public let cuadro: [[Double]]
    /// El ángulo del recorte, en grados.
    public let angulo: Double
    /// El tamaño de la vista en píxeles (la foto orientada).
    public let tamano: [Double]
    /// El tamaño del revelado recortado y orientado, en píxeles.
    public let recortado: [Double]
    /// El recorte en el marco enderezado (x0, y0, x1, y1), su proporción bloqueada (`nil` si va libre) y su volteo (a lo
    /// ancho, a lo alto): lo que necesitan los gestos.
    public let rect: [Double]
    public let proporcion: [Int]?
    public let volteo: [Bool]
    /// «Restringir al recorte» y el modo de la perspectiva automática (I13.5, G4).
    public let restringir: Bool
    public let perspectiva: String

    public var esquinas: [CGPoint] { cuadro.map { CGPoint(x: $0[0], y: $0[1]) } }
}

/// Lo que hace una pulsación de la herramienta de recorte (I13.5, G3): un asa de `crop.drag` (0–3 las esquinas, 4–7 las
/// mitades de los lados: arriba, derecha, abajo e izquierda; 8 el recorte entero, moverlo) o girar.
public enum PulsacionRecorte: Equatable, Sendable {
    case asa(Int)
    case girar
}

extension VistaRecorte {
    /// Las esquinas del recorte en un lienzo de `tam` (con y hacia abajo).
    public func esquinas(en tam: CGSize) -> [CGPoint] {
        cuadro.map { CGPoint(x: $0[0] * tam.width, y: $0[1] * tam.height) }
    }

    /// Las ocho asas en un lienzo de `tam`: las cuatro esquinas y las mitades de los lados (arriba, derecha, abajo,
    /// izquierda), como `crop_overlay` de Lightcraft.
    public func asas(en tam: CGSize) -> [CGPoint] {
        let q = esquinas(en: tam)
        guard q.count == 4 else { return [] }
        return q + (0..<4).map { i in CGPoint(x: (q[i].x + q[(i + 1) % 4].x) / 2, y: (q[i].y + q[(i + 1) % 4].y) / 2) }
    }

    /// El centro del recorte en un lienzo de `tam`: el pivote del giro (`crop_overlay_centre` de Lightcraft).
    public func centro(en tam: CGSize) -> CGPoint {
        let q = esquinas(en: tam)
        return CGPoint(x: q.map(\.x).reduce(0, +) / CGFloat(max(q.count, 1)), y: q.map(\.y).reduce(0, +) / CGFloat(max(q.count, 1)))
    }

    /// Si un punto en coordenadas del recorte cae dentro (`inside` de Lightcraft: el rect semiabierto, con x acotada a
    /// −1…2).
    public func contiene(_ s: CGPoint) -> Bool {
        guard rect.count == 4 else { return false }
        let x = min(max(Double(s.x), -1), 2), y = Double(s.y)
        return x >= rect[0] && x < rect[2] && y >= rect[1] && y < rect[3]
    }

    /// Qué hace una pulsación en `p` (lienzo de `tam`; `tolerancia`, 12 px de pantalla en unidades del lienzo): la primera
    /// asa a menos de la tolerancia, en su orden; si no, dentro del recorte (`dentro`, del motor), moverlo; si no, girar
    /// (`begin` de Lightcraft en su estilo por defecto).
    public func pulsacion(en p: CGPoint, tam: CGSize, tolerancia: CGFloat, dentro: Bool) -> PulsacionRecorte {
        if let i = asas(en: tam).firstIndex(where: { hypot($0.x - p.x, $0.y - p.y) < tolerancia }) { return .asa(i) }
        return dentro ? .asa(8) : .girar
    }

    /// Las asas en el orden de Tab: el recorte entero (8) y, desde la esquina que se ve más arriba a la izquierda, las demás en el
    /// sentido del reloj, también con la foto volteada (Lightcraft las recorre siempre por su número).
    public var ordenAsas: [Int] {
        guard tamano.count == 2 else { return [8] }
        let q = esquinas(en: CGSize(width: tamano[0], height: tamano[1]))
        guard q.count == 4 else { return [8] }
        var vuelta = [0, 4, 1, 5, 2, 6, 3, 7]
        if (q[1].x - q[0].x) * (q[2].y - q[1].y) - (q[1].y - q[0].y) * (q[2].x - q[1].x) < 0 { vuelta.reverse() }
        let primera = (0..<4).min { q[$0].x + q[$0].y < q[$1].x + q[$1].y } ?? 0
        let i = vuelta.firstIndex(of: primera) ?? 0
        return [8] + vuelta[i...] + vuelta[..<i]
    }

    /// La que elige Tab (o ⇧Tab, `atras`) después de `asa`.
    public func asaSiguiente(de asa: Int?, atras: Bool = false) -> Int {
        let o = ordenAsas
        guard let i = asa.flatMap({ o.firstIndex(of: $0) }) else { return atras ? o[o.count - 1] : o[0] }
        return o[(i + (atras ? o.count - 1 : 1)) % o.count]
    }

    /// Dónde está un asa (0–7) o el centro del recorte (8), de 0 a 1 en la vista.
    public func lugar(asa: Int) -> CGPoint {
        let uno = CGSize(width: 1, height: 1), a = asas(en: uno)
        return a.indices.contains(asa) ? a[asa] : centro(en: uno)
    }

    /// Lo que mueve `asa` una flecha, de 0 a 1 en la vista: `dx` y `dy` pasos del 0,1 % del lado largo de la foto. Con la
    /// proporción bloqueada una esquina sólo puede ir por su diagonal: va por ella el paso entero, hacia el lado de la flecha.
    /// (Arrastrarla en la dirección de la flecha, como Lightcraft, promedia lo que piden el ancho y el alto: medio paso, y con el
    /// recorte girado más de unos 26°, a veces hacia el otro lado.)
    public func pasoAsa(_ asa: Int, dx: Double, dy: Double) -> CGVector {
        guard tamano.count == 2, tamano[0] > 0, tamano[1] > 0 else { return .zero }
        let p = max(tamano[0], tamano[1]) / 1000
        var (x, y) = (dx * p, dy * p)
        if proporcion != nil, (0..<4).contains(asa) {
            let q = esquinas(en: CGSize(width: tamano[0], height: tamano[1])), a = q[asa], b = q[(asa + 2) % 4]
            let largo = hypot(a.x - b.x, a.y - b.y), lado = (a.x - b.x) * dx + (a.y - b.y) * dy
            guard largo > 0, lado != 0 else { return .zero }
            let k = hypot(dx, dy) * p / largo * (lado > 0 ? 1 : -1)
            (x, y) = ((a.x - b.x) * k, (a.y - b.y) * k)
        }
        return CGVector(dx: x / tamano[0], dy: y / tamano[1])
    }

    /// Cómo se llama la proporción bloqueada (`aspect_label` de Lightcraft): «Libre» sin bloquear; «Original» con la forma
    /// de la foto; el nombre de una propia si es la misma (T099); el de la de la lista que coincida, en cualquier orientación (a
    /// menos del 0,4 %); si no, `1,37 : 1`.
    public func nombreProporcion(_ lista: [ProporcionRecorte], propias: [ProporcionPropia] = []) -> String {
        let libre = lista.first { $0.id == "free" }?.nombre ?? "Libre"
        guard let p = proporcion, p.count == 2, p[0] > 0, p[1] > 0 else { return libre }
        let r = Double(p[0]) / Double(p[1])
        let es = { (q: Double) in q.isFinite && q > 0 && (abs(r - q) / q < 0.004 || abs(1 / r - q) / q < 0.004) }
        if tamano.count == 2, tamano[1] > 0, es(tamano[0] / tamano[1]) { return lista.first { $0.id == "original" }?.nombre ?? "Original" }
        if let suya = propias.first(where: { $0.es(p) }) { return suya.nombre }
        for e in lista {
            let partes = e.id.split(separator: "x")
            if partes.count == 2, let x = Double(partes[0]), let y = Double(partes[1]), es(x / y) { return e.nombre }
        }
        // Al volver a poner el candado, el motor guarda los píxeles del recorte: la forma es la misma y los números no.
        if let suya = propias.first(where: { es($0.ancho / $0.alto) }) { return suya.nombre }
        return String(format: "%.2f : 1", max(r, 1 / r)).replacingOccurrences(of: ".", with: ",")
    }
}

/// El giro de la herramienta de recorte (I13.5, G3), como `CropView::drag` de Lightcraft.
public enum GiroRecorte {
    /// El paso más corto entre dos ángulos del puntero, en radianes (`shortest_arc`): cruzar ±π no salta una vuelta.
    public static func arcoCorto(_ d: Double) -> Double {
        let tau = 2 * Double.pi
        let r = d.truncatingRemainder(dividingBy: tau)
        let e = r < 0 ? r + tau : r
        return e > .pi ? e - tau : e
    }

    /// El ángulo del recorte tras girar el puntero `giro` radianes (en el sentido de las agujas en pantalla) desde
    /// `inicial` grados: el enderezado va contra el giro del puntero (estilo «photoshop»), un solo volteo lo refleja, se
    /// acota a ±45° y se redondea a la centésima.
    public static func angulo(desde inicial: Double, giro: Double, volteo: [Bool]) -> Double {
        let grados = giro * 180 / .pi
        let delta = volteo.count == 2 && volteo[0] != volteo[1] ? -grados : grados
        return (min(max(inicial - delta, -45), 45) * 100).rounded() / 100
    }

    /// El ángulo del recorte que pide una línea de nivel dibujada a `grados` en pantalla (y hacia abajo), con la foto
    /// derecha (el estilo por defecto; `straighten_angle` de Lightcraft con `base` 0): se dobla al eje más cercano (una
    /// línea más cerca de la vertical endereza las verticales) y un solo volteo lo refleja. Redondeado a la centésima, como
    /// lo manda Lightcraft a `crop.straighten`.
    public static func conLinea(grados: Double, volteo: [Bool]) -> Double {
        guard grados.isFinite else { return 0 }
        var f = abs(grados) > 1e6 ? grados.truncatingRemainder(dividingBy: 90) : grados
        while f > 45 { f -= 90 }
        while f < -45 { f += 90 }
        let unVolteo = volteo.count == 2 && volteo[0] != volteo[1]
        return ((unVolteo ? f : -f) * 100).rounded() / 100
    }
}

extension DocumentoRevelado {
    /// La vista de la herramienta de recorte para una foto de `ancho` × `alto` (el original, sin orientar).
    public func vistaRecorte(ancho: Int, alto: Int) throws -> VistaRecorte {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop_view_json(json(), UInt32(ancho), UInt32(alto), &j, $0) }
        return try decodificar(VistaRecorte.self, tomar(j))
    }

    /// Este documento con el recorte, la orientación y la geometría de `otro`: el «antes» de una comparación con el mismo
    /// encuadre que el «después» (I13.5, G3, DT047).
    public func conGeometria(de otro: DocumentoRevelado) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_geometry_of(json(), otro.json(), &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Un punto de la vista (0–1 desde arriba a la izquierda) en coordenadas del recorte (las de `crop.drag` y `crop.box`),
    /// con el ángulo `angulo` (el del recorte al empezar el gesto).
    public func alRecorte(_ p: CGPoint, angulo: Double, ancho: Int, alto: Int) throws -> CGPoint {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop_point_json(json(), UInt32(ancho), UInt32(alto), p.x, p.y, angulo, &j, $0) }
        let v = try decodificar([Double].self, tomar(j))
        return CGPoint(x: v[0], y: v[1])
    }
}

/// Una guía de composición del recorte (las de Lightcraft; I13.5, G2, DT045).
public struct GuiaRecorte: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nombre: String

    public init(id: String, nombre: String) {
        self.id = id
        self.nombre = nombre
    }

    /// Las siete, en el orden del menú de Lightcraft («none» la última).
    public static func lista() throws -> [GuiaRecorte] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop_guides_json(&j, $0) }
        return try decodificar([GuiaRecorte].self, tomar(j))
    }

    /// Sus polilíneas sobre un recorte de `ancho` × `alto`, en coordenadas del recorte (0–1, `v` hacia abajo);
    /// `orientacion` (0–3) refleja el triángulo y la espiral (⇧O).
    public func trazos(orientacion: Int, ancho: Double, alto: Double) throws -> [[CGPoint]] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_crop_guide_paths_json(id, UInt8(orientacion & 3), ancho, alto, &j, $0) }
        let l = try decodificar([[[Double]]].self, tomar(j))
        return l.map { $0.map { CGPoint(x: $0[0], y: $0[1]) } }
    }
}

/// Lo que dice de un negativo color un técnico de laboratorio (0.6, DT086).
public struct JuicioNegativo: Codable, Equatable, Sendable {
    /// Las densidades leídas sobre la base de la película, por canal.
    public struct Lectura: Codable, Equatable, Sendable {
        public let base, media, negro, blanco: [Double]
        public let vacio: Double
        public let foto: [Double]
    }

    public struct Hallazgo: Codable, Equatable, Sendable, Identifiable {
        public let id: String
        public let titulo: String
        public let detalle: String
        /// Si la copia del laboratorio lo arregla; si no, está en la película.
        public let arregla: Bool
    }

    public let lectura: Lectura
    public let hallazgos: [Hallazgo]
    public let propone: Bool
    /// Si la propuesta pone también el preset «Noritsu».
    public let preset: Bool
}

/// Una mota o una pelusa que se propone quitar, o un retoque ya puesto (0.5, DT085). `puntos` y `radio` son los del motor;
/// `vista`, el trazo de 0 a 1 desde arriba a la izquierda de la vista, y `radio_vista`, en anchos de la vista.
public struct Mota: Codable, Equatable, Sendable {
    public let puntos: [[Double]]
    public let radio: Double
    public let vista: [[Double]]
    public let radio_vista: Double
    public let pico: Double
    public let nota: Double

    public init(puntos: [[Double]], radio: Double, vista: [[Double]], radio_vista: Double, pico: Double, nota: Double) {
        (self.puntos, self.radio, self.vista, self.radio_vista, self.pico, self.nota) = (puntos, radio, vista, radio_vista, pico, nota)
    }

    /// La distancia de un punto de la vista al trazo, en anchos de la vista. `aspecto`, su alto entre su ancho.
    public func distancia(x: Double, y: Double, aspecto: Double) -> Double {
        let t = vista.filter { $0.count == 2 }.map { (x: $0[0], y: $0[1] * aspecto) }
        let p = (x: x, y: y * aspecto)
        guard let a = t.first else { return .infinity }
        if t.count == 1 { return hypot(p.x - a.x, p.y - a.y) }
        return zip(t, t.dropFirst()).map { a, b in
            let (dx, dy) = (b.x - a.x, b.y - a.y), l = dx * dx + dy * dy
            let k = l > 0 ? min(max(((p.x - a.x) * dx + (p.y - a.y) * dy) / l, 0), 1) : 0
            return hypot(p.x - a.x - k * dx, p.y - a.y - k * dy)
        }.min() ?? .infinity
    }
}

/// Lo elegido en la conversión de un negativo (I13.2, D7; el negativo color, B1).
public struct EleccionesNegativo: Decodable, Equatable, Sendable {
    /// El tono con que convierte: el elegido o el del preset; `nil` sin conversión.
    public let tono: String?
    /// La base elegida con el cuentagotas, en sRGB lineal (0–1); `nil` si convierte con la medida.
    public let base: [Double]?
    /// El punto gris elegido con el cuentagotas, en sRGB lineal (0–1); `nil` sin elegir (B1).
    public let gris: [Double]?
    /// En un negativo color (B1): el preset de película, el aspecto y el balance con que convierte (los elegidos o los del
    /// preset), y «Medir» (`true`, neutro; `false`, el color de la escena). `nil` en otro material.
    public let preset: String?
    public let aspecto: String?
    public let balance: String?
    public let neutro: Bool?
    /// La medida cogió algo que no es película, como el portanegativos: hay que recortar y volver a medir (T041).
    public let opaco: Bool
}

/// Una opción de una lista de la conversión del negativo color, con su nombre en español (B1).
public struct OpcionNegativo: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nombre: String
}

/// Las listas de la conversión del negativo color (B1), en el orden de los menús de Lightcraft: los presets de película,
/// los aspectos de color y los balances.
public struct ListasNegativoColor: Decodable, Equatable, Sendable {
    public let presets: [OpcionNegativo]
    public let aspectos: [OpcionNegativo]
    public let balances: [OpcionNegativo]

    public static func delMotor() throws -> ListasNegativoColor {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_negative_colour_lists_json(&j, $0) }
        return try decodificar(ListasNegativoColor.self, tomar(j))
    }
}

/// Un tono de la conversión del negativo (de `lightcraft_film`), con su nombre en español (I13.2, D7, DT033).
public struct TonoNegativo: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nombre: String

    /// Los 13, en el orden del menú de Lightcraft.
    public static func lista() throws -> [TonoNegativo] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_negative_tones_json(&j, $0) }
        return try decodificar([TonoNegativo].self, tomar(j))
    }
}

/// Una receta de revelado propia (I13.4, X7, DT041): el revelado de una foto y los grupos que se pegan al aplicarla (ids
/// de Lightcraft, en el orden de D3); `grupos` es `nil` en una de documento entero, las de 0.1.
public struct RecetaRevelado: Decodable, Identifiable, Equatable, Hashable, Sendable, EnCarpeta {
    public let id: Int64
    public let nombre: String
    public let grupos: [String]?
    /// Si está entre las favoritas (I13.4, X9, DT043): salen primero.
    public let favorita: Bool
    /// La carpeta en que sale (T026, DT143).
    public let carpeta: String?

    enum CodingKeys: String, CodingKey {
        case id, nombre = "name", grupos = "groups", favorita = "favorite", carpeta = "folder"
    }
}

/// Lo que se guarda en la biblioteca con su nombre y, si se quiere, en una carpeta: las recetas y los ajustes de máscara.
public protocol EnCarpeta {
    var carpeta: String? { get }
}

extension EnCarpeta {
    /// Como salen en los menús: primero lo suelto y después cada carpeta, por su nombre. Dentro, en su orden.
    public static func porCarpetas(_ todo: [Self]) -> [(carpeta: String?, dentro: [Self])] {
        let grupos = Dictionary(grouping: todo, by: \.carpeta)
        let nombres = grupos.keys.compactMap(\.self).sorted { $0.localizedStandardCompare($1) == .orderedAscending }
        return ([nil] + nombres).compactMap { c in grupos[c].map { (c, $0) } }
    }
}

/// Un grupo de «Elegir ajustes para copiar», los de Lightcraft con su nombre en español (I13.2, D3).
public struct GrupoAjustes: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nombre: String
    public let porDefecto: Bool

    public static func lista() throws -> [GrupoAjustes] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_groups_json(&j, $0) }
        return try decodificar([GrupoAjustes].self, tomar(j))
    }

    /// Lo que no viaja entre materiales distintos, de los grupos pedidos (T095): la conversión, o sólo la medida del escaneo.
    public static func delNegativo(_ grupos: [String]) -> String {
        !grupos.contains("convertNegative") && grupos.contains("negativeMeasurement") ? "La medida del escaneo" : "La conversión del negativo"
    }
}

/// Una receta de exportación (I13.4, X4, DT038): su nombre y sus parámetros, con los nombres de `app.export` de Lightcraft,
/// tal como los lee el motor. Las de fábrica no tienen `id` (son del motor) y dicen su nombre en Lightcraft; las propias,
/// guardadas en la biblioteca, tienen `id`.
public struct RecetaExportacion: Equatable, Hashable, Sendable {
    public let id: Int64?
    public let nombre: String
    public let nombreLightcraft: String?
    /// Los parámetros, en JSON con las claves ordenadas.
    public let parametros: String

    /// De fábrica: las que trae el motor de Lightcraft (`nombreLightcraft`); las propias tienen `id`.
    public var deFabrica: Bool { nombreLightcraft != nil }

    /// Una receta sin guardar, con sus parámetros en JSON (para exportar con ella sin pasar por la biblioteca).
    public init(nombre: String, parametros: String) {
        self.init(id: nil, nombre: nombre, nombreLightcraft: nil, parametros: parametros)
    }

    init(id: Int64?, nombre: String, nombreLightcraft: String?, parametros: String) {
        self.id = id; self.nombre = nombre; self.nombreLightcraft = nombreLightcraft; self.parametros = parametros
    }

    /// Las recetas de una respuesta de la biblioteca (`builtin_export_recipes`, `export_recipes`).
    static func lista(_ json: String) throws -> [RecetaExportacion] {
        guard let a = try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [[String: Any]] else {
            throw CedarError(codigo: 99, mensaje: "El motor no devolvió una lista de recetas de exportación")
        }
        return try a.map(una)
    }

    static func una(_ json: String) throws -> RecetaExportacion {
        guard let d = try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any] else {
            throw CedarError(codigo: 99, mensaje: "El motor no devolvió una receta de exportación")
        }
        return try una(d)
    }

    private static func una(_ d: [String: Any]) throws -> RecetaExportacion {
        guard let nombre = d["name"] as? String, let p = d["params"], JSONSerialization.isValidJSONObject(p) else {
            throw CedarError(codigo: 99, mensaje: "Receta de exportación sin nombre o sin parámetros")
        }
        let datos = try JSONSerialization.data(withJSONObject: p, options: [.sortedKeys])
        return RecetaExportacion(id: (d["id"] as? NSNumber)?.int64Value, nombre: nombre,
                                 nombreLightcraft: d["lightcraft"] as? String,
                                 parametros: String(decoding: datos, as: UTF8.self))
    }
}

/// Qué hacer en un lote si el fichero ya existe (I13.4, X5, DT039): un nombre que cogió una foto anterior del mismo lote se
/// numera siempre.
public enum Conflicto: String, Codable, Sendable, CaseIterable {
    case numerar = "unique", sobrescribir = "overwrite", omitir = "skip"
}

/// Cómo se exportó la última vez con la hoja (T025): la receta y sus campos tal como se usaron (con los cambios sin guardar),
/// la carpeta y qué hacer si el fichero ya existe. Vive en un fichero junto a la biblioteca, así que cada una tiene lo suyo.
public struct UltimaExportacion: Codable, Equatable, Sendable {
    /// El nombre de la receta elegida: la hoja vuelve a ella, tal como está guardada.
    public var receta: String
    /// Si los campos no eran los de la receta guardada.
    public var cambiada: Bool
    /// Los campos con que se exportó, en la forma completa del motor.
    public var parametros: String
    /// Si cada foto salió junto a su original.
    public var juntoAlOriginal: Bool
    /// La última carpeta elegida, aunque la última vez fuera junto a los originales; `nil`, ninguna todavía.
    public var carpeta: String?
    public var conflicto: Conflicto

    public init(receta: String, cambiada: Bool, campos: CamposExportacion, carpeta: String?, conflicto: Conflicto) {
        self.receta = receta; self.cambiada = cambiada; parametros = campos.parametros
        juntoAlOriginal = campos.juntoAlOriginal; self.carpeta = carpeta; self.conflicto = conflicto
    }

    /// Dónde se guarda la de una biblioteca.
    public static func fichero(biblioteca: String) -> URL {
        URL(fileURLWithPath: biblioteca).deletingPathExtension().appendingPathExtension("ultima_exportacion.json")
    }

    /// La de una biblioteca; `nil` si nunca se exportó. Un fichero que no se entiende es un error, no un «nunca».
    public static func leer(biblioteca: String) throws -> UltimaExportacion? {
        let u = fichero(biblioteca: biblioteca)
        guard FileManager.default.fileExists(atPath: u.path) else { return nil }
        return try JSONDecoder().decode(Self.self, from: Data(contentsOf: u))
    }

    public func guardar(biblioteca: String) throws {
        let e = JSONEncoder()
        e.outputFormatting = [.sortedKeys, .prettyPrinted]
        try e.encode(self).write(to: Self.fichero(biblioteca: biblioteca), options: .atomic)
    }

    /// Lo que hará repetirla, para el menú: «Web 2048» a «Salidas».
    public var descripcion: String {
        let sitio = juntoAlOriginal ? "junto a cada original" : "a «\(((carpeta ?? "") as NSString).lastPathComponent)»"
        return "«\(receta)»" + (cambiada ? " con cambios, " : " ") + sitio
    }

    /// Por qué no se puede repetir, o `nil`: sin su carpeta no se exporta ni se crea otra, que en un disco sin conectar
    /// dejaría las fotos en otro sitio.
    public var impedimento: String? {
        if juntoAlOriginal { return nil }
        guard let c = carpeta else { return "No se sabe en qué carpeta fue la última vez." }
        var esCarpeta: ObjCBool = false
        let esta = FileManager.default.fileExists(atPath: c, isDirectory: &esCarpeta)
        return esta && esCarpeta.boolValue ? nil : "La carpeta de la última vez no está: \(c)"
    }
}

/// Lo que pasó con una foto de un lote.
public enum ResultadoLote: Equatable, Sendable {
    case exportada(InformeExportacion)
    case omitida(ruta: String)
    case fallida(mensaje: String, codigo: Int32)
    case cancelada
}

/// El informe de una foto de un lote: su original y lo que pasó.
public struct EntradaLote: Decodable, Equatable, Sendable {
    public let original: String
    public let resultado: ResultadoLote

    private enum Claves: String, CodingKey { case source, exported, skipped, failed, cancelled }
    private struct Omitida: Decodable { let path: String }
    private struct Fallida: Decodable { let error: String; let code: Int32 }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Claves.self)
        original = try c.decode(String.self, forKey: .source)
        if let r = try c.decodeIfPresent(InformeExportacion.self, forKey: .exported) {
            resultado = .exportada(r)
        } else if let o = try c.decodeIfPresent(Omitida.self, forKey: .skipped) {
            resultado = .omitida(ruta: o.path)
        } else if let f = try c.decodeIfPresent(Fallida.self, forKey: .failed) {
            resultado = .fallida(mensaje: f.error, codigo: f.code)
        } else if c.contains(.cancelled) {
            resultado = .cancelada
        } else {
            throw DecodingError.dataCorruptedError(forKey: .source, in: c, debugDescription: "una foto del lote sin resultado")
        }
    }
}

/// El informe de un lote: uno por foto y en su orden, cuántas se revelaron a la vez como mucho (`pico`) frente al límite
/// (`carriles`), y si se canceló.
public struct InformeLote: Decodable, Equatable, Sendable {
    public let entradas: [EntradaLote]
    public let carriles: Int
    public let pico: Int
    public let cancelado: Bool

    private enum CodingKeys: String, CodingKey {
        case entradas = "entries", carriles = "lanes", pico = "peak", cancelado = "cancelled"
    }
}

/// Los campos de una receta de exportación, tal como los edita la hoja de exportar (I13.4, X6): salen de sus parámetros
/// en forma completa (`completarReceta`, todo explícito como lo guarda la biblioteca) y vuelven a parámetros con
/// `parametros`.
public struct CamposExportacion: Equatable, Sendable {
    public enum Formato: String, CaseIterable, Sendable { case jpeg, tiff }

    /// El tamaño de salida (`resize` de Lightcraft); `nil`, el de la foto.
    public struct Tamano: Equatable, Sendable {
        public var modo: String
        public var valor: Double
        /// La segunda medida de «dimensiones» y «ancho y alto».
        public var alto: Int
        public var noAmpliar: Bool
        public init(modo: String = "longEdge", valor: Double = 2048, alto: Int = 0, noAmpliar: Bool = true) {
            self.modo = modo; self.valor = valor; self.alto = alto; self.noAmpliar = noAmpliar
        }
    }

    /// Los derechos de una receta (`rights` de Lightcraft). Cada uno, `nil`: el del original; un texto: ése en su lugar; en
    /// blanco: el fichero sale sin él.
    public struct Derechos: Equatable, Sendable {
        public var autor, copyright, condiciones, enlace: String?
        /// `copyrighted`, `publicDomain`, `unknown` (el fichero no lo dice) o `nil`.
        public var estado: String?
        /// Alguno cambia lo del original.
        public var hay: Bool { self != Derechos() }

        public init(autor: String? = nil, copyright: String? = nil, estado: String? = nil, condiciones: String? = nil, enlace: String? = nil) {
            self.autor = autor; self.copyright = copyright; self.estado = estado; self.condiciones = condiciones; self.enlace = enlace
        }

        init(json o: [String: Any]) {
            func t(_ k: String) -> String? { o[k] as? String }
            self.init(autor: t("creator"), copyright: t("copyright"), estado: t("copyrightStatus"), condiciones: t("usageTerms"), enlace: t("copyrightUrl"))
        }

        var json: [String: Any] {
            ["creator": autor, "copyright": copyright, "copyrightStatus": estado, "usageTerms": condiciones, "copyrightUrl": enlace].compactMapValues { $0 }
        }
    }

    public var formato: Formato
    public var calidad: Int
    /// 8 o 16, en TIFF.
    public var bits: Int
    /// «original» (el de la foto) o uno de los de `espacios`.
    public var espacio: String
    public var tamano: Tamano?
    public var enfoque: String
    public var cantidadEnfoque: String
    public var metadatos: String
    public var quitarUbicacion: Bool
    /// Una foto que sale sin color, en un canal (T012).
    public var gris: Bool
    /// Los derechos que la receta escribe en lugar de los del original (T025).
    public var derechos: Derechos
    /// El nombre de cada fichero, con las fichas de Lightcraft y las de carrete (I13.4, X8, DT042); `{name}` es el del
    /// original.
    public var nombre: String
    /// El primer número de `{seq}` (0 cuenta como 1, como en Lightcraft).
    public var inicio: Int
    /// Cada fichero en la carpeta de su original en lugar de en una que se elige al exportar.
    public var juntoAlOriginal: Bool
    /// La subcarpeta, que también admite fichas (`{date:%Y}/{carrete}`); vacía, ninguna.
    public var subcarpeta: String

    /// Las fichas que llena CedarLabs, para la ayuda de la hoja.
    public static let fichas = "{name} {seq} {seq:4} {date} {date:%Y-%m-%d} {folder} {camera} {lens} {iso} {title} "
        + "{creator} {carrete} {fotograma} {fotograma:2} {emulsion}"

    /// Los valores que admite el motor, con su nombre en la hoja (los de Lightcraft, DT038).
    public static let espacios = [("original", "El de la foto"), ("srgb", "sRGB"), ("displayP3", "Display P3"),
                                  ("adobeRgb", "Adobe RGB (1998)"), ("proPhoto", "ProPhoto RGB"), ("rec2020", "Rec. 2020")]
    public static let modosTamano = [("longEdge", "Lado largo"), ("shortEdge", "Lado corto"), ("width", "Ancho"),
                                     ("height", "Alto"), ("widthHeight", "Ancho y alto"), ("dimensions", "Dimensiones (gire como gire)"),
                                     ("megapixels", "Megapíxeles"), ("percent", "Porcentaje")]
    public static let enfoques = [("none", "Sin enfoque"), ("screen", "Pantalla"), ("matte", "Papel mate"), ("glossy", "Papel brillo")]
    public static let cantidades = [("low", "Bajo"), ("standard", "Normal"), ("high", "Alto")]
    public static let estadosDerechos = [("copyrighted", "Con derechos reservados"), ("publicDomain", "Dominio público"), ("unknown", "Sin decirlo")]
    public static let politicasMetadatos = [("all", "Todos"), ("allExceptCamera", "Todos menos los de la cámara"),
                                            ("copyright", "Sólo los derechos"), ("none", "Ninguno")]

    public init(receta: RecetaExportacion) throws { try self.init(parametros: receta.parametros) }

    /// De unos parámetros cualesquiera que el motor admita (los mínimos de una de fábrica, los completos de una propia).
    public init(parametros: String) throws {
        let completa = try completarReceta(parametros)
        guard let o = try JSONSerialization.jsonObject(with: Data(completa.utf8)) as? [String: Any],
              let f = (o["format"] as? String).flatMap(Formato.init(rawValue:)) else {
            throw CedarError(codigo: 99, mensaje: "El motor devolvió una receta sin formato: \(completa)")
        }
        func texto(_ k: String) throws -> String {
            guard let s = o[k] as? String else { throw CedarError(codigo: 99, mensaje: "Receta sin «\(k)»: \(completa)") }
            return s
        }
        formato = f
        calidad = (o["quality"] as? NSNumber)?.intValue ?? 92
        bits = (o["bitDepth"] as? NSNumber)?.intValue ?? 16
        espacio = try texto("colorSpace")
        if let r = o["resize"] as? [String: Any] {
            tamano = Tamano(modo: (r["mode"] as? String) ?? "longEdge", valor: (r["value"] as? NSNumber)?.doubleValue ?? 0,
                            alto: (r["height"] as? NSNumber)?.intValue ?? 0, noAmpliar: (r["dontEnlarge"] as? Bool) ?? true)
        } else {
            tamano = nil
        }
        enfoque = try texto("sharpen")
        cantidadEnfoque = try texto("sharpenAmount")
        metadatos = try texto("metadata")
        quitarUbicacion = (o["removeLocation"] as? Bool) ?? false
        gris = (o["grayIfNeutral"] as? Bool) ?? false
        derechos = Derechos(json: o["rights"] as? [String: Any] ?? [:])
        // La forma completa sólo los trae si no son los de siempre.
        nombre = (o["naming"] as? String) ?? "{name}"
        inicio = (o["startNumber"] as? NSNumber)?.intValue ?? 1
        juntoAlOriginal = (o["destinationMode"] as? String) == "sameAsOriginal"
        subcarpeta = (o["subfolder"] as? String) ?? ""
    }

    /// Los parámetros de estos campos, con las claves de Lightcraft y en su forma completa.
    public var parametros: String {
        var o: [String: Any] = ["format": formato.rawValue, "colorSpace": espacio, "sharpen": enfoque,
                                "sharpenAmount": cantidadEnfoque, "metadata": metadatos, "removeLocation": quitarUbicacion]
        switch formato {
        case .jpeg: o["quality"] = calidad
        case .tiff: o["bitDepth"] = bits
        }
        if let t = tamano {
            o["resize"] = ["mode": t.modo, "value": t.valor, "height": t.alto, "dontEnlarge": t.noAmpliar] as [String: Any]
            o["dontEnlarge"] = t.noAmpliar
        } else {
            o["longEdge"] = 0
        }
        if gris { o["grayIfNeutral"] = true }
        if derechos.hay { o["rights"] = derechos.json }
        if nombre != "{name}" { o["naming"] = nombre }
        if inicio != 1 { o["startNumber"] = inicio }
        if juntoAlOriginal { o["destinationMode"] = "sameAsOriginal" }
        if !subcarpeta.isEmpty { o["subfolder"] = subcarpeta }
        return String(decoding: (try? JSONSerialization.data(withJSONObject: o, options: [.sortedKeys])) ?? Data("{}".utf8),
                      as: UTF8.self)
    }
}
