import CCedarBridge
import CoreGraphics
import Foundation
import os

/// Llama a una función del motor y convierte su código y su mensaje en un `CedarError`.
@inline(__always)
func llamar(_ f: (UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Int32) throws {
    var err: UnsafeMutablePointer<CChar>? = nil
    let codigo = f(&err)
    if codigo != CEDAR_OK {
        let mensaje = err.map { String(cString: $0) } ?? "error \(codigo) sin mensaje"
        cedar_string_free(err)
        throw CedarError(codigo: codigo, mensaje: mensaje)
    }
    cedar_string_free(err)
}

/// Toma una cadena entregada por el motor y la libera.
func tomar(_ p: UnsafeMutablePointer<CChar>?) -> String? {
    guard let p else { return nil }
    defer { cedar_string_free(p) }
    return String(cString: p)
}

func decodificar<T: Decodable>(_ t: T.Type, _ json: String?) throws -> T {
    guard let json else { throw CedarError(codigo: 99, mensaje: "El motor no devolvió datos") }
    return try JSONDecoder().decode(t, from: Data(json.utf8))
}

/// Versión del motor enlazado.
public var versionMotor: String { String(cString: cedar_engine_version()) }

/// Cuántos búferes de render del motor siguen vivos (entregados y no liberados). Lo usan las comprobaciones de memoria
/// (§36.19): tras soltar las imágenes tiene que volver a 0.
public enum ContadorBuferes {
    nonisolated(unsafe) private static var vivos = 0
    private static let candado = NSLock()
    public static var actuales: Int { candado.withLock { vivos } }
    static func sumar() { candado.withLock { vivos += 1 } }
    static func restar() { candado.withLock { vivos -= 1 } }
}

/// Una señal de cancelación del motor. Una por petición: la app la activa cuando la petición queda vieja.
public final class Cancelacion: @unchecked Sendable {
    let puntero: OpaquePointer
    public init() { puntero = cedar_cancel_new() }
    public func cancelar() { cedar_cancel_request(puntero) }
    deinit { cedar_cancel_free(puntero) }
}

/// El tamaño del borrador de los arrastres de deslizador (I13.6, F4): `DragScale` de Lightcraft, en el motor. Un arrastre
/// va a tamaño completo si la GPU dibuja la vista y ese control en esa foto no se sabe lento; si sus borradores pasan de
/// largo el presupuesto, baja a 0,6 hasta que acaba, y un par lento empieza pequeño un rato.
public final class EscalaArrastre: @unchecked Sendable {
    let puntero: OpaquePointer
    public init() { puntero = cedar_drag_scale_new() }
    deinit { cedar_drag_scale_free(puntero) }

    /// La escala de este paso (1 o 0,6), o `nil` sin arrastre (`control` nil acaba el que hubiera). `visto`, la clave de la
    /// vista en pantalla; `ahora`, un reloj en segundos.
    public func escala(foto: Int64, control: String?, gpu: Bool, visto: UInt64?, ahora: Double) -> Float? {
        var s: Float = 0
        let visto = visto.map { Int64(truncatingIfNeeded: $0) } ?? -1
        let r = control.map { c in
            try? llamar { cedar_drag_scale_scale(puntero, UInt64(bitPattern: foto), c, gpu ? 1 : 0, visto, ahora, &s, $0) }
        } ?? (try? llamar { cedar_drag_scale_scale(puntero, UInt64(bitPattern: foto), nil, gpu ? 1 : 0, visto, ahora, &s, $0) })
        guard r != nil, s > 0 else { return nil }
        return s
    }

    /// Un borrador que llegó: `clave` lo identifica, `ms` lo que tardó en llegar.
    public func observar(clave: UInt64, ms: Double) {
        _ = try? llamar { cedar_drag_scale_observe(puntero, clave, ms, .nan, $0) }
    }
}

/// El lado mayor (px) del borrador de un paso de arrastre (T038, la regla de Lightcraft): la foto dibujada a `dibujado` px
/// en un lienzo de `lienzo` px (lados mayores, en píxeles físicos), `nativo` el lado mayor de la foto tal como se enseña y
/// `escala` la de `EscalaArrastre` (1 o 0,6). Al tamaño dibujado, sin pasar del lienzo, en pasos de 64, sin pasar del nativo ni
/// de 2560.
public func ladoBorrador(dibujado: Double, lienzo: Double, nativo: Int, escala: Float) -> Int {
    Int(cedar_draft_edge(Float(dibujado), Float(lienzo), UInt32(clamping: max(0, nativo)), escala))
}

/// Crea el dispositivo de la GPU en otro hilo, ya (I13.6, F4: el `warm_up` de Lightcraft); vuelve al momento.
public func prepararGPU() { cedar_gpu_prepare() }

/// El proceso va a acabar (I13.6, F4: el `shutdown` de la app de Lightcraft, su #620): nada nuevo a la GPU y espera hasta
/// `tope` a lo que está dentro del driver (a un `prepararGPU` en curso, hasta 30 s). `true` si no queda nada dentro. Sin
/// vuelta atrás: lo que se revele después va por la CPU.
@discardableResult
public func cerrarGPU(tope: TimeInterval = 2) -> Bool { cedar_gpu_shutdown(UInt64(max(0, tope) * 1000)) == 1 }

/// Los parámetros de una receta de exportación en su forma completa (I13.4, X6): leídos como el motor y con todo
/// explícito. Una receta que el motor no admite da su error con el motivo.
public func completarReceta(_ parametros: String) throws -> String {
    var j: UnsafeMutablePointer<CChar>? = nil
    try llamar { cedar_export_recipe_complete(parametros, &j, $0) }
    return tomar(j) ?? "{}"
}

/// Cuántas fotos de un lote van hechas y cuántas son (I13.4, X5): el lote lo escribe y se lee desde cualquier hilo
/// mientras corre.
public final class Progreso: @unchecked Sendable {
    let puntero: OpaquePointer
    public init() { puntero = cedar_progress_new() }
    deinit { cedar_progress_free(puntero) }

    public var hechasYTotal: (hechas: Int, total: Int) {
        var h: UInt64 = 0, t: UInt64 = 0
        cedar_progress_get(puntero, &h, &t)
        return (Int(h), Int(t))
    }
}

/// El carrete de una foto de un lote, para las fichas `{carrete}`, `{fotograma}` y `{emulsion}` del nombre y la
/// subcarpeta (I13.4, X8).
public struct CarreteDeFoto: Equatable, Sendable {
    public var carrete: String
    public var fotograma: Int?
    public var emulsion: String
    public init(carrete: String, fotograma: Int? = nil, emulsion: String = "") {
        self.carrete = carrete; self.fotograma = fotograma; self.emulsion = emulsion
    }
}

/// Exporta por lotes (I13.4, X5, DT039; X8, DT042): cada foto (su original y su documento) con `receta` a `carpeta` o, si
/// la receta lo dice, junto a su original (`carpeta` puede ser `nil`), con el nombre y la subcarpeta de la receta. Un
/// fallo de una foto va en su informe y el lote sigue; cancelar no escribe ninguna más. `proteger`: originales sobre los
/// que nunca escribir además de los del lote (los de la biblioteca). `carriles`: `nil`, el límite de Lightcraft.
/// `carretes`: el de cada foto, en su orden (vacío, ninguna en un carrete). `datos`: lo escrito a mano de cada una (T018). `hora`: la del lote para `{date}` y `{hour}`
/// en la subcarpeta (ISO 8601, hora local); `nil`, la del reloj.
public func exportarLote(_ fotos: [(original: String, documento: any DocumentoMotor)], a carpeta: String?,
                         receta: RecetaExportacion, conflicto: Conflicto = .numerar, proteger: [String] = [],
                         carriles: Int? = nil, carretes: [CarreteDeFoto?] = [], datos: [DatosFoto] = [], hora: String? = nil,
                         cancelacion: Cancelacion? = nil, progreso: Progreso? = nil) throws -> InformeLote {
    let items: [[String: Any]] = try fotos.enumerated().map { i, f in
        var it: [String: Any] = ["source": f.original,
                                 "document": try JSONSerialization.jsonObject(with: Data(f.documento.json().utf8))]
        if carretes.indices.contains(i), let c = carretes[i] {
            var film: [String: Any] = ["roll": c.carrete, "emulsion": c.emulsion]
            if let n = c.fotograma { film["frame"] = n }
            it["film"] = film
        }
        if datos.indices.contains(i), datos[i] != DatosFoto() {
            it["info"] = try JSONSerialization.jsonObject(with: Data(datos[i].json().utf8))
        }
        return it
    }
    var peticion: [String: Any] = [
        "items": items, "conflict": conflicto.rawValue, "protect": proteger,
        "recipe": try JSONSerialization.jsonObject(with: Data(receta.parametros.utf8)),
    ]
    if let carpeta { peticion["dir"] = carpeta }
    if let hora { peticion["now"] = hora }
    if let carriles { peticion["lanes"] = carriles }
    let json = String(decoding: try JSONSerialization.data(withJSONObject: peticion, options: [.sortedKeys]), as: UTF8.self)
    var j: UnsafeMutablePointer<CChar>? = nil
    try llamar { cedar_export_batch(json, cancelacion?.puntero, progreso?.puntero, &j, $0) }
    return try decodificar(InformeLote.self, tomar(j))
}

/// Una imagen abierta en el motor. El motor la deja usar desde varios hilos a la vez (FFI_CONTRACT), así que la clase es
/// `Sendable`; se libera al soltar la última referencia.
public final class SesionMotor: @unchecked Sendable {
    let puntero: OpaquePointer
    public let info: InfoImagen
    /// El perfil de la imagen como espacio de color de CoreGraphics: lo que etiqueta cada `CGImage` (ColorSync hace la
    /// transformación a la pantalla; el motor no convierte nada, §36.23).
    public let espacioColor: CGColorSpace
    public let perfilICC: Data
    /// Los espacios con que el motor etiqueta sus búferes (el de la imagen en el proceso 1, Display P3 en el 2), creados
    /// una vez por perfil.
    private let espacios = OSAllocatedUnfairLock(initialState: [Data: CGColorSpace]())

    public init(ruta: String) throws {
        var p: OpaquePointer? = nil
        try llamar { cedar_session_open(ruta, &p, $0) }
        guard let p else { throw CedarError(codigo: 99, mensaje: "El motor no devolvió la sesión") }
        puntero = p
        do {
            var j: UnsafeMutablePointer<CChar>? = nil
            try llamar { cedar_session_info_json(p, &j, $0) }
            info = try decodificar(InfoImagen.self, tomar(j))
            var datos: UnsafePointer<UInt8>? = nil
            var largo = 0
            try llamar { cedar_session_icc(p, &datos, &largo, $0) }
            perfilICC = Data(bytes: datos!, count: largo)
            guard let cs = CGColorSpace(iccData: perfilICC as CFData) else {
                throw CedarError(codigo: 4, mensaje: "ColorSync no acepta el perfil de la imagen")
            }
            espacioColor = cs
        } catch {
            cedar_session_free(p)
            throw error
        }
    }

    deinit { cedar_session_free(puntero) }

    /// Revela la imagen. `ladoMayor` 0 = resolución completa. Bloquea el hilo que llama: se usa desde `Revelador`, nunca
    /// desde el principal (§36.20).
    /// Con `paraPantalla`, la imagen lleva su `SuperficieVista`.
    public func revelar(_ doc: any DocumentoMotor, ladoMayor: Int, bits: Int = 8, marcaRecorte: Bool = false,
                        cancelacion: Cancelacion? = nil, paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar {
            cedar_session_render(puntero, json, UInt32(ladoMayor), UInt32(bits), marcaRecorte, cancelacion?.puntero, &b, $0)
        }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }

    /// La vista de la herramienta de recorte (I13.5, G3, DT046): la foto entera, orientada y volteada, sin el recorte ni su
    /// ángulo, a 8 bits. Sólo para el revelado de 0.2. Bloquea el hilo que llama, como `revelar`.
    public func revelarSinRecorte(_ doc: DocumentoRevelado, ladoMayor: Int, cancelacion: Cancelacion? = nil,
                                  paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar { cedar_session_render_uncropped(puntero, json, UInt32(ladoMayor), cancelacion?.puntero, &b, $0) }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }

    /// La vista de 8 bits con una máscara pintada encima (T069, M3), con la cobertura que usa el revelado. Bloquea el hilo
    /// que llama, como `revelar`.
    public func revelarConMascara(_ doc: DocumentoRevelado, mascara: Int64, color: ColorMascara, ladoMayor: Int, cancelacion: Cancelacion? = nil,
                                  paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar { cedar_session_render_mask(puntero, json, UInt32(clamping: mascara), UInt32(color.rawValue), UInt32(ladoMayor), cancelacion?.puntero, &b, $0) }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }

    /// La vista de 8 bits que ayuda a mover un control (T088): lo que se quema o se pierde, o lo que mira el enfoque. Bloquea el hilo
    /// que llama, como `revelar`.
    public func revelarControl(_ doc: DocumentoRevelado, control: String, ladoMayor: Int, cancelacion: Cancelacion? = nil,
                               paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar { cedar_session_render_control(puntero, json, control, UInt32(ladoMayor), cancelacion?.puntero, &b, $0) }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }

    /// Las motas en blanco sobre negro (T088); `sensibilidad`, de 0 a 100.
    public func revelarMotas(_ doc: DocumentoRevelado, sensibilidad: Int, ladoMayor: Int, cancelacion: Cancelacion? = nil,
                             paraPantalla: Bool = false) throws -> CGImage {
        var b = CedarImageBuffer()
        let json = doc.json()
        try llamar { cedar_session_render_spots(puntero, json, UInt32(clamping: sensibilidad), UInt32(ladoMayor), cancelacion?.puntero, &b, $0) }
        return try imagen(de: b, paraPantalla: paraPantalla)
    }

    /// T038: calcula ya (en el pool de fondo del motor, y vuelve al acabar) los modelos de ruido que necesitará el primer
    /// borrador de un arrastre del ruido de color a `ladoMayor` px; `true` si calculó algo. `sinRecorte`, el de la vista de la
    /// herramienta de recorte abierta.
    @discardableResult
    public func precalentarRuido(_ doc: any DocumentoMotor, ladoMayor: Int, sinRecorte: Bool = false) throws -> Bool {
        var hecho: Int32 = 0
        try llamar { cedar_session_prewarm_noise(puntero, doc.json(), UInt32(max(0, ladoMayor)), sinRecorte ? 0 : 1, &hecho, $0) }
        return hecho != 0
    }

    /// Mide el negativo (base, negro y blanco) y devuelve el documento con la medida. `borde`, la fracción de cada lado que
    /// se ignora (la de los autores, 0,08). Un documento digital, o una imagen sin rango, es un error.
    public func medirNegativo(_ doc: DocumentoRevelado, borde: Double = 0.08) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_measure_negative(puntero, doc.json(), borde, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El cuentagotas de la base (I13.2, D7): el color del escaneo alrededor del punto (`x`, `y`) de la vista, de 0 a 1 con
    /// el recorte y la orientación del documento, es la base de la película; la conversión pasa a «Avanzada» y, sin
    /// medida, mide antes. Un documento sin conversión es un error.
    public func elegirBase(_ doc: DocumentoRevelado, x: Double, y: Double) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_pick_negative_base(puntero, doc.json(), x, y, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El cuentagotas de los rangos (T069, M5): el documento con el color de un punto de la vista (0–1) en un rango, y la máscara
    /// elegida después. En cuál: el de `parte` de la elegida; con `op`, uno nuevo que se junta con ella; si no, una máscara nueva que
    /// se llama `nombre`. `suma` (⇧) lo añade a lo que hay.
    public func elegirRango(_ doc: DocumentoRevelado, en p: CGPoint, clase: String, parte: Int?, op: String?, nombre: String, suma: Bool,
                            elegida: Int64?) throws -> (documento: DocumentoRevelado, elegida: Int64?) {
        var q: [String: Any] = ["clase": clase, "suma": suma]
        if let parte { q["parte"] = parte } else if let op { q["op"] = op } else { q["name"] = nombre }
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: q), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        var id: Int64 = -1
        try llamar { cedar_session_pick_range(puntero, doc.json(), elegida ?? -1, p.x, p.y, texto, &j, &id, $0) }
        return (DocumentoRevelado(normalizado: tomar(j) ?? ""), id < 0 ? nil : id)
    }

    /// El cuentagotas del punto gris (B1): como `elegirBase`, y el color leído es lo que debe salir gris. Sólo en un
    /// negativo color.
    public func elegirGris(_ doc: DocumentoRevelado, x: Double, y: Double) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_pick_negative_gray(puntero, doc.json(), x, y, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El juicio de un técnico de laboratorio sobre un negativo color (0.6, DT086): qué le pasa y si se propone corregirlo. No
    /// cambia nada. En otro material, o si no se ve la base de la película, error.
    public func juzgarNegativo(_ doc: DocumentoRevelado) throws -> JuicioNegativo {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_judge_negative(puntero, doc.json(), &j, $0) }
        return try decodificar(JuicioNegativo.self, tomar(j))
    }

    /// El documento con la copia que haría un laboratorio: lo que propone `juzgarNegativo`.
    public func copiaDeLaboratorio(_ doc: DocumentoRevelado) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_lab_print(puntero, doc.json(), &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Las motas y pelusas que se ven en el escaneo dentro del recorte (0.5, DT085), de la que más lo parece a la que menos.
    /// No cambia nada. `sensibilidad`, de 0 a 100. La búsqueda se guarda: repetirla con otra sensibilidad es inmediata. En una
    /// foto digital, error.
    public func buscarMotas(_ doc: DocumentoRevelado, sensibilidad: Double) throws -> [Mota] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_find_dust(puntero, doc.json(), sensibilidad, &j, $0) }
        return try decodificar([Mota].self, tomar(j))
    }

    /// El documento con esas motas quitadas: cada una, un retoque.
    public func quitarMotas(_ doc: DocumentoRevelado, _ motas: [Mota]) throws -> DocumentoRevelado {
        let lista = String(decoding: try JSONEncoder().encode(motas), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_remove_dust(puntero, doc.json(), lista, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Un clic (un punto) o un arrastre de la herramienta de retocar: `puntos`, de 0 a 1 desde arriba a la izquierda de la
    /// vista; `radio`, en anchos de la vista. Con un clic en una mota se quita entera; si no, lo marcado.
    public func retocar(_ doc: DocumentoRevelado, puntos: [CGPoint], radio: Double) throws -> DocumentoRevelado {
        let lista = String(decoding: try JSONEncoder().encode(puntos.map { [Double($0.x), Double($0.y)] }), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_retouch(puntero, doc.json(), lista, radio, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Los retoques del documento donde se ven, en su orden.
    public func retoques(_ doc: DocumentoRevelado) throws -> [Mota] {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_retouches_json(puntero, doc.json(), &j, $0) }
        return try decodificar([Mota].self, tomar(j))
    }

    /// «Medir» de un negativo color (B1): `neutra`, la media de la escena gris; si no, la escena con su color. Cambiarlo
    /// vuelve a medir el escaneo, como en Lightcraft. En otro material, error.
    public func conMedida(neutra: Bool, _ doc: DocumentoRevelado) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_negative_balance(puntero, doc.json(), neutra ? 1 : 0, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Mide el velo de una diapositiva (el negro de cada canal, en la montura: la franja de `borde` de cada lado) y devuelve
    /// el documento con la medida, que el revelado resta (DT024). Si la franja no es oscura y uniforme, o el documento no es
    /// una diapositiva, es un error que lo dice.
    public func medirVelo(_ doc: DocumentoRevelado, borde: Double = Double(CEDAR_SLIDE_BORDER)) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_measure_slide(puntero, doc.json(), borde, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El «Auto» del ángulo (I13.5, G4, DT048): la inclinación que Lightcraft halla en las líneas de la foto, hasta 5°, y el
    /// documento enderezado con ella (el recorte se reajusta como al girarlo a mano). `angulo` es `nil` si no hay líneas
    /// dominantes; entonces el documento vuelve igual.
    public func autoEnderezar(_ doc: DocumentoRevelado) throws -> (documento: DocumentoRevelado, angulo: Double?) {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_auto_straighten(puntero, doc.json(), &j, $0) }
        let (doc, o) = try Self.conDocumento(tomar(j))
        return (doc, o["angle"] as? Double)
    }

    /// Por qué no se recorta al fotograma (T097).
    public enum SinFotograma: String, Sendable {
        case sinBase = "sin_base", sinBorde = "sin_borde", noCuadra = "no_cuadra"
    }

    /// «Recortar al fotograma» (T097): busca el fotograma de 35 mm en el escaneo de un negativo con margen y devuelve el documento con el
    /// recorte y el giro que lo dejan solo, y el negativo vuelto a medir dentro. Si no se ve con seguridad, por qué, y el documento igual.
    public func recortarAlFotograma(_ doc: DocumentoRevelado) throws -> (documento: DocumentoRevelado, motivo: SinFotograma?) {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_crop_to_frame(puntero, doc.json(), &j, $0) }
        let (d, o) = try Self.conDocumento(tomar(j))
        return (d, (o["reason"] as? String).flatMap(SinFotograma.init))
    }

    /// La perspectiva automática (`geometry.upright`, I13.5, G4): analiza la foto y guarda la corrección del modo (`off`,
    /// `auto`, `level`, `vertical`, `full`); si no puede hacerla entera, la `nota` dice por qué y qué hizo en su lugar.
    public func perspectiva(_ doc: DocumentoRevelado, modo: String) throws -> (documento: DocumentoRevelado, nota: String?) {
        var j: UnsafeMutablePointer<CChar>? = nil
        let p = String(decoding: try JSONSerialization.data(withJSONObject: ["mode": modo]), as: UTF8.self)
        try llamar { cedar_session_upright(puntero, doc.json(), p, &j, $0) }
        let (d, o) = try Self.conDocumento(tomar(j))
        return (d, o["nota"] as? String)
    }

    /// `{"doc": {…}, …}` de la frontera: el documento (normalizado por el motor) y el resto de campos.
    private static func conDocumento(_ json: String?) throws -> (DocumentoRevelado, [String: Any]) {
        guard let d = json?.data(using: .utf8), let o = try JSONSerialization.jsonObject(with: d) as? [String: Any],
              let doc = o["doc"], JSONSerialization.isValidJSONObject(doc)
        else { throw CedarError(codigo: 99, mensaje: "El motor no devolvió el documento") }
        let texto = String(decoding: try JSONSerialization.data(withJSONObject: doc), as: UTF8.self)
        return (try DocumentoRevelado(json: texto), o)
    }

    /// El mapa de lo no capturado (I11) al tamaño de un render de `ladoMayor`: un código por píxel (`MapaCaptura.Codigo`)
    /// y cuántos hay de cada uno. Con geometría, el original pasa por la misma transformación que el revelado (I13.5, G5).
    public func mapaCaptura(_ doc: DocumentoRevelado, ladoMayor: Int) throws -> MapaCaptura {
        var b = CedarImageBuffer()
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_capture_map(puntero, doc.json(), UInt32(ladoMayor), &b, &j, $0) }
        defer { cedar_buffer_free(b.owner) }
        let resumen = try decodificar(MapaCaptura.Resumen.self, tomar(j))
        let codigos = [UInt8](UnsafeBufferPointer(start: b.data, count: b.len))
        return MapaCaptura(ancho: Int(b.width), alto: Int(b.height), codigos: codigos, cuentas: resumen.counts,
                           fueraDeGama: resumen.outside_working_gamut)
    }

    /// Crea el `CGImage` sobre los píxeles del motor, sin copiarlos: el proveedor de datos los libera en el motor cuando
    /// CoreGraphics suelta la imagen.
    func imagen(de b: CedarImageBuffer, paraPantalla: Bool = false) throws -> CGImage {
        ContadorBuferes.sumar()
        let liberar: CGDataProviderReleaseDataCallback = { info, _, _ in
            cedar_buffer_free(info)
            ContadorBuferes.restar()
        }
        guard let proveedor = CGDataProvider(dataInfo: b.owner, data: b.data, size: b.len, releaseData: liberar) else {
            cedar_buffer_free(b.owner)
            ContadorBuferes.restar()
            throw CedarError(codigo: 99, mensaje: "No se pudo crear el proveedor de datos")
        }
        let perfil = Data(bytes: b.icc, count: b.icc_len)
        let espacio: CGColorSpace? = perfil == perfilICC ? espacioColor : espacios.withLock { cache in
            if let e = cache[perfil] { return e }
            let e = CGColorSpace(iccData: perfil as CFData)
            cache[perfil] = e
            return e
        }
        guard let espacio else {
            cedar_buffer_free(b.owner)
            ContadorBuferes.restar()
            throw CedarError(codigo: 4, mensaje: "ColorSync no acepta el perfil del búfer del motor")
        }
        let rgb = b.channels == 4
        var info = rgb ? CGImageAlphaInfo.noneSkipLast.rawValue : CGImageAlphaInfo.none.rawValue
        if b.bits_per_component == 16 { info |= CGBitmapInfo.byteOrder16Little.rawValue }
        guard let img = CGImage(
            width: Int(b.width), height: Int(b.height), bitsPerComponent: Int(b.bits_per_component),
            bitsPerPixel: Int(b.bits_per_component * b.channels), bytesPerRow: b.bytes_per_row, space: espacio,
            bitmapInfo: CGBitmapInfo(rawValue: info), provider: proveedor, decode: nil, shouldInterpolate: true,
            intent: .defaultIntent)
        else { throw CedarError(codigo: 99, mensaje: "CoreGraphics no acepta el búfer del motor") }
        if paraPantalla { SuperficieVista.preparar(img, datos: b.data, espacio: espacio) }
        return img
    }

    public func histograma(_ doc: any DocumentoMotor) throws -> Histograma {
        var j: UnsafeMutablePointer<CChar>? = nil
        let json = doc.json()
        try llamar { cedar_session_histogram_json(puntero, json, &j, $0) }
        return try decodificar(Histograma.self, tomar(j))
    }

    /// Exporta a resolución completa. Con `espacio`, **convierte** a él (los mismos colores con otros números, I12); sin
    /// él, sale en el espacio del documento (el asignado, el del original o Display P3).
    public func exportar(_ doc: any DocumentoMotor, a destino: String, formato: FormatoExportacion,
                         espacio: EspacioColor? = nil, opciones: OpcionesSalida? = nil,
                         cancelacion: Cancelacion? = nil) throws -> InformeExportacion {
        let (f, q): (UInt32, UInt32) = switch formato {
        case .tiff8: (UInt32(CEDAR_EXPORT_TIFF8), 0)
        case .tiff16: (UInt32(CEDAR_EXPORT_TIFF16), 0)
        case let .jpeg(c): (UInt32(CEDAR_EXPORT_JPEG), UInt32(c))
        }
        var j: UnsafeMutablePointer<CChar>? = nil
        let json = doc.json()
        // Sin opciones, `cedar_session_export_in` (la de antes); con ellas, su JSON.
        let o = try opciones.map { String(decoding: try JSONEncoder().encode($0), as: UTF8.self) }
        try llamar {
            cedar_session_export_with(puntero, json, destino, f, q, espacio?.rawValue, o, cancelacion?.puntero, &j, $0)
        }
        return try decodificar(InformeExportacion.self, tomar(j))
    }

    /// Exporta con una receta (I13.4, X4, DT038): el formato, el espacio y las opciones salen de sus parámetros.
    public func exportar(_ doc: any DocumentoMotor, a destino: String, receta: RecetaExportacion,
                         cancelacion: Cancelacion? = nil) throws -> InformeExportacion {
        var j: UnsafeMutablePointer<CChar>? = nil
        let json = doc.json()
        try llamar {
            cedar_session_export_recipe(puntero, json, destino, receta.parametros, cancelacion?.puntero, &j, $0)
        }
        return try decodificar(InformeExportacion.self, tomar(j))
    }

    /// La vista de 8 bits del revelado de 0.2 por la GPU, o no (I13.6, F2, DT051). La exportación va siempre por la CPU.
    public func usarGPU(_ on: Bool) {
        try? llamar { cedar_session_set_gpu(puntero, on ? 1 : 0, $0) }
    }

    /// Cuántas vistas hizo la GPU y, si la última que se le pidió salió de la CPU, por qué.
    public var estadoGPU: EstadoGPU {
        var j: UnsafeMutablePointer<CChar>? = nil
        guard (try? llamar({ cedar_session_stats_json(puntero, &j, $0) })) != nil,
              let e = try? decodificar(EstadoGPU.self, tomar(j)) else { return EstadoGPU(gpu_renders: 0, gpu_fallback: "sin estadísticas") }
        return e
    }

    public var contadores: Contadores {
        var j: UnsafeMutablePointer<CChar>? = nil
        guard (try? llamar({ cedar_session_stats_json(puntero, &j, $0) })) != nil,
              let c = try? decodificar(Contadores.self, tomar(j)) else { return Contadores(proxy: 0, source_counts: 0, tone_lut: 0, apply: 0) }
        return c
    }
}

/// Valida un documento con el motor y lo devuelve normalizado.
public func normalizar(_ json: String) throws -> DocumentoEdicion {
    var j: UnsafeMutablePointer<CChar>? = nil
    try llamar { cedar_edit_normalize(json, &j, $0) }
    return try decodificar(DocumentoEdicion.self, tomar(j))
}
