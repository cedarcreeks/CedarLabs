import CCedarBridge
import Foundation

/// La biblioteca SQLite del motor (DT007): fotogramas por referencia, carretes, versiones y recetas (§26).
public final class BibliotecaMotor: @unchecked Sendable {
    let puntero: OpaquePointer
    public let ruta: String

    public init(ruta: String) throws {
        var p: OpaquePointer? = nil
        try llamar { cedar_library_open(ruta, &p, $0) }
        guard let p else { throw CedarError(codigo: 99, mensaje: "El motor no devolvió la biblioteca") }
        puntero = p
        self.ruta = ruta
    }

    deinit { cedar_library_free(puntero) }

    /// Dónde está la biblioteca por defecto, en Application Support.
    public static var rutaPorDefecto: String {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("CedarLabs", isDirectory: true).appendingPathComponent("biblioteca.sqlite").path
    }

    /// Junta en el fichero de la biblioteca lo que siga en su auxiliar: al cerrar la app, para que quien lo copie se lo lleve todo.
    public func juntar() throws { _ = try pedir("flush") }

    // ── La biblioteca como fichero, sin abrirla (T090, DT121) ──

    private static func pedir(_ ruta: String, _ peticion: [String: String]) throws -> String? {
        let p = String(decoding: try JSONSerialization.data(withJSONObject: peticion, options: [.sortedKeys]), as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_library_file_request(ruta, p, &j, $0) }
        return tomar(j)
    }

    /// Las copias que se pueden recuperar, la última primero.
    public static func copias(de ruta: String) throws -> [CopiaBiblioteca] {
        try decodificar([CopiaBiblioteca].self, pedir(ruta, ["op": "copies"]))
    }

    /// Hace la copia de hoy, si no está. Devuelve si la ha hecho.
    @discardableResult
    public static func copiarSiToca(_ ruta: String) throws -> Bool {
        try decodificar(String?.self, pedir(ruta, ["op": "copy_if_due"])) != nil
    }

    /// Pone una copia en el sitio de la biblioteca, que queda apartada. Con ella cerrada. Devuelve dónde queda la apartada.
    public static func recuperar(_ copia: CopiaBiblioteca, en ruta: String) throws -> String? {
        try decodificar(String?.self, pedir(ruta, ["op": "restore", "copy": copia.path]))
    }

    /// Aparta la biblioteca: al abrirla otra vez, será una vacía. Con ella cerrada. Devuelve dónde queda la apartada.
    public static func empezarDeNuevo(en ruta: String) throws -> String? {
        try decodificar(String?.self, pedir(ruta, ["op": "start_over"]))
    }

    /// Importa la imagen de una sesión como fotograma, en un carrete o suelto.
    public func anadir(_ s: SesionMotor, carrete: Int64? = nil) throws -> Foto {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_library_import(puntero, s.puntero, carrete ?? 0, &j, $0) }
        return try decodificar(Foto.self, tomar(j))
    }

    /// Una petición a la biblioteca (DT019): `op` y sus campos; devuelve la respuesta en JSON.
    func pedir(_ op: String, _ campos: [String: Any] = [:]) throws -> String {
        var d = campos
        d["op"] = op
        let datos = try JSONSerialization.data(withJSONObject: d, options: [.sortedKeys])
        let peticion = String(decoding: datos, as: UTF8.self)
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_library_request(puntero, peticion, &j, $0) }
        return tomar(j) ?? "null"
    }

    // ── Recetas de exportación (I13.4, X4, DT038) ──

    /// Las 6 de fábrica de Lightcraft que caben en §27.2, en su orden.
    public func recetasExportacionDeFabrica() throws -> [RecetaExportacion] {
        try RecetaExportacion.lista(pedir("builtin_export_recipes"))
    }

    /// Las propias, por nombre.
    public func recetasExportacion() throws -> [RecetaExportacion] {
        try RecetaExportacion.lista(pedir("export_recipes"))
    }

    /// Guarda una receta propia; `parametros` en JSON. El motor la lee antes y la guarda con todo explícito.
    public func crearRecetaExportacion(_ nombre: String, parametros: String) throws -> RecetaExportacion {
        let p = try JSONSerialization.jsonObject(with: Data(parametros.utf8))
        return try RecetaExportacion.una(pedir("create_export_recipe", ["name": nombre, "params": p]))
    }

    public func renombrarRecetaExportacion(_ id: Int64, a nombre: String) throws -> RecetaExportacion {
        try RecetaExportacion.una(pedir("rename_export_recipe", ["id": id, "name": nombre]))
    }

    public func borrarRecetaExportacion(_ id: Int64) throws {
        _ = try pedir("remove_export_recipe", ["id": id])
    }

    // ── Ajustes de máscara guardados (T071, DT141) ──

    /// Por nombre.
    public func ajustesMascara() throws -> [AjustesMascara] {
        try decodificar([AjustesMascara].self, pedir("mask_effects"))
    }

    public func crearAjustesMascara(_ nombre: String, _ ajustes: [String: Double], carpeta: String? = nil) throws -> AjustesMascara {
        try decodificar(AjustesMascara.self, pedir("create_mask_effect", ["name": nombre, "adjust": ajustes, "folder": carpeta ?? NSNull()]))
    }

    /// Guarda unos traídos de fuera sin pisar los que hay (DT144): con su nombre y sus valores ya están y no se repiten; con su
    /// nombre y otros valores, llevan un número. Dice si son nuevos.
    public func importarAjustesMascara(_ nombre: String, _ ajustes: [String: Double], carpeta: String) throws -> Bool {
        let hay = Dictionary(try ajustesMascara().map { ($0.nombre, $0) }) { a, _ in a }
        let suyo = nombre.trimmingCharacters(in: .whitespacesAndNewlines)
        for n in 1... {
            let libre = n == 1 ? suyo : "\(suyo) \(n)"
            if let ya = hay[libre] {
                if ya.son(ajustes) { return false }
                continue
            }
            _ = try crearAjustesMascara(libre, ajustes, carpeta: carpeta)
            return true
        }
        return false
    }

    /// Cambia sus valores; las fotos donde se pusieron no cambian.
    public func cambiarAjustesMascara(_ id: Int64, _ ajustes: [String: Double]) throws -> AjustesMascara {
        try decodificar(AjustesMascara.self, pedir("update_mask_effect", ["id": id, "adjust": ajustes]))
    }

    public func renombrarAjustesMascara(_ id: Int64, a nombre: String) throws -> AjustesMascara {
        try decodificar(AjustesMascara.self, pedir("rename_mask_effect", ["id": id, "name": nombre]))
    }

    public func borrarAjustesMascara(_ id: Int64) throws {
        _ = try pedir("remove_mask_effect", ["id": id])
    }

    /// Elimina los de una carpeta, con ella.
    public func borrarCarpetaAjustesMascara(_ carpeta: String) throws {
        _ = try pedir("remove_mask_effect_folder", ["folder": carpeta])
    }

    // ── Recetas de revelado (I13.4, X7, DT041) ──

    /// Las propias, por nombre.
    public func recetasRevelado() throws -> [RecetaRevelado] {
        try decodificar([RecetaRevelado].self, pedir("recipes"))
    }

    /// Guarda el revelado de una foto como receta con los grupos que se pegarán al aplicarla (al menos uno; la biblioteca
    /// los guarda en el orden de D3).
    public func crearRecetaRevelado(_ nombre: String, documento: DocumentoRevelado, grupos: [String]) throws -> RecetaRevelado {
        try decodificar(RecetaRevelado.self, pedir("create_recipe", ["name": nombre, "document": objeto(documento), "groups": grupos]))
    }

    public func renombrarRecetaRevelado(_ id: Int64, a nombre: String) throws -> RecetaRevelado {
        try decodificar(RecetaRevelado.self, pedir("rename_recipe", ["id": id, "name": nombre]))
    }

    /// Cambia el revelado de una receta (T026, DT143): lo que pega, su nombre y lo demás se quedan.
    public func cambiarRecetaRevelado(_ id: Int64, documento: DocumentoRevelado) throws -> RecetaRevelado {
        try decodificar(RecetaRevelado.self, pedir("update_recipe", ["id": id, "document": objeto(documento)]))
    }

    /// Pone una receta en una carpeta; con `nil` o en blanco, la saca.
    public func moverRecetaRevelado(_ id: Int64, a carpeta: String?) throws -> RecetaRevelado {
        try decodificar(RecetaRevelado.self, pedir("set_recipe_folder", ["id": id, "folder": carpeta ?? NSNull()]))
    }

    public func borrarRecetaRevelado(_ id: Int64) throws {
        _ = try pedir("remove_recipe", ["id": id])
    }

    /// Marca o desmarca una receta como favorita (I13.4, X9, DT043). No cambia ninguna foto.
    public func marcarRecetaFavorita(_ id: Int64, _ favorita: Bool) throws -> RecetaRevelado {
        try decodificar(RecetaRevelado.self, pedir("set_recipe_favorite", ["id": id, "favorite": favorita]))
    }

    /// Los presets de fábrica favoritos, por su id (`lc.…`) y en el orden de su lista.
    public func presetsFavoritos() throws -> [String] {
        try decodificar([String].self, pedir("favorite_presets"))
    }

    /// Marca o desmarca un preset de fábrica como favorito; devuelve los favoritos. Un id que no es de un preset, error.
    public func marcarPresetFavorito(_ id: String, _ favorito: Bool) throws -> [String] {
        try decodificar([String].self, pedir("set_preset_favorite", ["id": id, "favorite": favorito]))
    }

    /// El revelado guardado en una receta.
    public func documentoDeReceta(_ id: Int64) throws -> Documento {
        try Documento(json: pedir("load_recipe", ["id": id]))
    }

    /// Un documento de edición como objeto JSON, para meterlo en una petición.
    private func objeto(_ doc: any DocumentoMotor) throws -> Any {
        try JSONSerialization.jsonObject(with: Data(doc.json().utf8))
    }

    /// Todos los fotogramas; con `carrete`, los de ese carrete; con `sueltos`, los que no tienen.
    public func fotos(carrete: Int64? = nil, sueltos: Bool = false) throws -> [Foto] {
        var c: [String: Any] = [:]
        if let carrete { c["roll"] = carrete }
        if sueltos { c["loose"] = true }
        return try decodificar([Foto].self, pedir("frames", c))
    }

    /// `paso`: el nombre con el que queda en el historial de la foto (T084).
    public func guardar(_ doc: any DocumentoMotor, foto: Int64, paso: String? = nil) throws {
        var c: [String: Any] = ["frame": foto, "document": try objeto(doc)]
        if let paso { c["step"] = paso }
        _ = try pedir("save_edit", c)
    }

    /// El documento actual del fotograma, del esquema que sea.
    public func documento(foto: Int64) throws -> Documento? {
        let r = try pedir("load_edit", ["frame": foto])
        return r == "null" ? nil : try Documento(json: r)
    }

    /// La edición del proceso 1. Si el fotograma ya tiene un revelado del proceso 2, es un error (no `nil`): quien lo
    /// tomara por «sin editar» guardaría un neutro encima.
    public func edicion(foto: Int64) throws -> DocumentoEdicion? {
        switch try documento(foto: foto) {
        case nil: return nil
        case let .proceso1(d): return d
        case .proceso2:
            throw CedarError(codigo: 5, mensaje: "El fotograma tiene un revelado del proceso 2, que esta pantalla aún no edita")
        }
    }

    public enum Integridad: String, Sendable, Decodable { case intacto = "Unchanged", modificado = "Modified", noEsta = "Missing" }

    public func comprobar(foto: Int64) throws -> Integridad {
        try decodificar(Integridad.self, pedir("verify", ["id": foto]))
    }

    public func quitar(foto: Int64) throws {
        _ = try pedir("remove_frame", ["id": foto])
    }

    // ── Carretes ──

    public func carretes() throws -> [Carrete] { try decodificar([Carrete].self, pedir("rolls")) }

    private func campos(_ d: DatosCarrete) throws -> Any {
        try JSONSerialization.jsonObject(with: JSONEncoder().encode(d))
    }

    public func crearCarrete(_ d: DatosCarrete) throws -> Carrete {
        try decodificar(Carrete.self, pedir("create_roll", ["fields": campos(d)]))
    }

    public func cambiarCarrete(_ id: Int64, _ d: DatosCarrete) throws -> Carrete {
        try decodificar(Carrete.self, pedir("update_roll", ["id": id, "fields": campos(d)]))
    }

    public func borrarCarrete(_ id: Int64) throws { _ = try pedir("remove_roll", ["id": id]) }

    /// Apunta cómo se escaneó el original de un fotograma (§26.4, B2): el escáner, la resolución, la unidad
    /// (`flatbed`, `positive_transparency` o `negative_transparency`) y cuándo (segundos desde 1970). Dos veces con lo mismo
    /// no cambia nada; con otros datos es un error, porque describe el archivo maestro.
    public func apuntarEscaneo(foto: Int64, escaner: String, ppp: Int, modo: String, fecha: Int64) throws -> Foto {
        let scan: [String: Any] = ["scanner": escaner, "resolution_dpi": ppp, "mode": modo, "scanned_at": fecha]
        return try decodificar(Foto.self, pedir("record_scan", ["id": foto, "scan": scan]))
    }

    /// Pone un fotograma en un carrete (o lo saca, con `nil`) con un número (o el siguiente libre).
    public func colocar(foto: Int64, carrete: Int64?, numero: Int64? = nil) throws -> Foto {
        var c: [String: Any] = ["id": foto, "roll": carrete.map { $0 as Any } ?? NSNull(), "number": NSNull()]
        if let numero { c["number"] = numero }
        return try decodificar(Foto.self, pedir("place_frame", c))
    }

    // ── Versiones ──

    public func versiones(foto: Int64) throws -> [VersionFoto] {
        try decodificar([VersionFoto].self, pedir("versions", ["frame": foto]))
    }

    public func crearVersion(foto: Int64, nombre: String, _ doc: any DocumentoMotor) throws -> VersionFoto {
        try decodificar(VersionFoto.self, pedir("create_version", ["frame": foto, "name": nombre, "document": objeto(doc)]))
    }

    public func elegirVersion(_ id: Int64) throws -> Foto {
        try decodificar(Foto.self, pedir("set_current_version", ["id": id]))
    }

    /// El documento de una versión, sea o no la actual.
    public func documento(version: Int64) throws -> Documento {
        try Documento(json: pedir("load_version", ["id": version]))
    }

    /// Cambia el nombre de una versión. Vacío, o el de otra versión del mismo fotograma, es un error del motor.
    @discardableResult
    public func renombrarVersion(_ id: Int64, nombre: String) throws -> VersionFoto {
        try decodificar(VersionFoto.self, pedir("rename_version", ["id": id, "name": nombre]))
    }

    /// Borra una versión que no es la actual. La actual, el motor la rechaza («elige otra antes de borrarla») y no borra nada.
    public func borrarVersion(_ id: Int64) throws {
        _ = try pedir("remove_version", ["id": id])
    }

    // MARK: La interpretación del carrete (A4, DT023)

    /// La interpretación que comparte el carrete, en el JSON del motor (Swift no replica su estructura), o `nil`.
    public func interpretacionCompartida(carrete: Int64) throws -> String? {
        let r = try pedir("roll_shared", ["id": carrete])
        return r == "null" ? nil : r
    }

    /// El carrete pasa a compartir la interpretación de un documento (material, conversión y su medida): la toman ya las
    /// versiones que la siguen, sin cambiar su revelado. Con `nil`, deja de compartir. Devuelve cuántas versiones cambiaron.
    @discardableResult
    public func compartirInterpretacion(carrete: Int64, de doc: DocumentoRevelado?) throws -> Int {
        var interpretacion: Any = NSNull()
        if let doc {
            let j = try JSONSerialization.jsonObject(with: Data(doc.json().utf8)) as? [String: Any]
            guard let i = j?["interpretation"] else {
                throw CedarError(codigo: 5, mensaje: "El documento no trae interpretación")
            }
            interpretacion = i
        }
        return try decodificar(Int.self, pedir("set_roll_shared", ["id": carrete, "interpretation": interpretacion]))
    }

    /// Que una versión siga la interpretación de su carrete o sea una excepción con la suya.
    @discardableResult
    public func seguirCarrete(version: Int64, _ sigue: Bool) throws -> VersionFoto {
        try decodificar(VersionFoto.self, pedir("follow_roll", ["id": version, "follows": sigue]))
    }

    /// El documento con que empieza un fotograma sin versiones: el neutro, con la interpretación de su carrete si la comparte.
    public func documentoInicial(foto: Int64) throws -> DocumentoRevelado {
        try DocumentoRevelado(json: pedir("initial_document", ["frame": foto]))
    }
}

/// Guardar en una foto que sigue la interpretación de su carrete (DT035, DT105).
extension BibliotecaMotor {
    private func interpretacion(_ json: String?) -> NSDictionary? {
        json.flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? NSDictionary }
    }

    private func suInterpretacion(_ doc: any DocumentoMotor) -> NSDictionary? {
        interpretacion(doc.json())?["interpretation"] as? NSDictionary
    }

    /// Guarda un documento en la versión actual de una foto. Si ésta sigue la interpretación de su carrete y el documento trae
    /// otra, antes deja de seguirla: el motor no la guarda en una que la sigue (DT023). Devuelve si la ha separado.
    @discardableResult
    public func guardarAparte(_ doc: any DocumentoMotor, en f: Foto, paso: String? = nil) throws -> Bool {
        let v = try versiones(foto: f.id).first(where: \.current)
        // Sin versiones, la primera seguirá al carrete si el documento trae la suya.
        guard v?.follows_roll ?? true, let c = f.roll_id, let compartida = interpretacion(try interpretacionCompartida(carrete: c)),
              suInterpretacion(doc) != compartida else {
            try guardar(doc, foto: f.id, paso: paso)
            return false
        }
        if let v { try seguirCarrete(version: v.id, false) }
        do { try guardar(doc, foto: f.id, paso: paso) } catch {
            if let v { _ = try? seguirCarrete(version: v.id, true) }
            throw error
        }
        return true
    }

    /// Al deshacer lo que la separó: la versión actual vuelve a seguir a su carrete, si lo que tiene es justo lo suyo. Si el
    /// carrete comparte ya otra interpretación, seguirla le cambiaría el aspecto: no la sigue, y devuelve `false`.
    public func volverAlCarrete(_ f: Foto) throws -> Bool {
        guard let v = try versiones(foto: f.id).first(where: \.current), let c = f.roll_id, let d = try documento(foto: f.id),
              let compartida = interpretacion(try interpretacionCompartida(carrete: c)), suInterpretacion(d) == compartida else { return false }
        return v.follows_roll ? true : try seguirCarrete(version: v.id, true).follows_roll
    }
}
