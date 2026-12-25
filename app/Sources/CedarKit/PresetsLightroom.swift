import CCedarBridge
import Foundation

/// Un preset de Lightroom o de Camera Raw (Photoshop) leído por el motor (T047, DT077). `ajustes` es el JSON parcial que
/// aplica `DocumentoRevelado.conAjustes`; `perdido`, lo que el fichero lleva y CedarLabs no trae.
public struct PresetLightroom: Identifiable, Equatable, Sendable {
    /// Su ruta dentro de la carpeta: el fichero manda, y no hay dos iguales.
    public let id: String
    public let nombre: String
    public let grupo: String
    public let ajustes: String
    public let perdido: [String]
}

/// Un preset escrito para Lightroom y Camera Raw: el texto de su `.xmp` y lo que allí no existe.
public struct PresetEscrito: Decodable, Equatable, Sendable {
    public let xmp: String
    public let noCaben: [String]

    /// De qué sale: el revelado de una foto, un preset de fábrica o unos ajustes parciales.
    public enum Fuente {
        case revelado(DocumentoRevelado)
        case fabrica(String)
        case ajustes(String)
    }

    public static func de(_ f: Fuente, nombre: String, grupo: String = "CedarLabs") throws -> PresetEscrito {
        var j: UnsafeMutablePointer<CChar>? = nil
        switch f {
        case let .revelado(d): try llamar { cedar_develop_lightroom_write(nombre, grupo, d.texto, nil, nil, &j, $0) }
        case let .fabrica(id): try llamar { cedar_develop_lightroom_write(nombre, grupo, nil, id, nil, &j, $0) }
        case let .ajustes(a): try llamar { cedar_develop_lightroom_write(nombre, grupo, nil, nil, a, &j, $0) }
        }
        return try decodificar(PresetEscrito.self, tomar(j))
    }
}

/// La carpeta de los presets importados: una subcarpeta por grupo y dentro los ficheros, tal como llegaron. Es la única
/// copia de la verdad: se lee al abrir la app, y quitar un preset es quitar su fichero.
public struct CarpetaPresets: Sendable {
    public let url: URL
    public static let sinGrupo = "Importados"
    static let extensiones: Set<String> = ["xmp", "lrtemplate"]
    static let fotos: Set<String> = ["dng", "jpg", "jpeg", "tif", "tiff"]

    public init(_ url: URL) { self.url = url }

    private struct Leido: Decodable {
        let nombre: String
        let grupo: String?
        let ajustes: String
        let perdido: [String]
        let deMascara: Bool
    }

    private static func leer(_ f: URL) throws -> Leido {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_lightroom_read(f.path, &j, $0) }
        return try decodificar(Leido.self, tomar(j))
    }

    /// Por qué no entra un fichero. El motor abre lo que no entiende con «no se pudo decodificar la imagen», y un preset no lo es.
    private static func dicho(_ e: any Error) -> String {
        let s = "\(e)", imagen = "no se pudo decodificar la imagen: "
        return s.hasPrefix(imagen) ? String(s.dropFirst(imagen.count)) : s
    }

    /// Un nombre de grupo o de preset como nombre de fichero: sin barras, sin punto delante (sería oculto, o «..») y corto.
    public static func nombreDeFichero(_ s: String) -> String {
        let limpio = s.map { "/:\\\0".contains($0) || $0.isNewline ? "-" : String($0) }.joined().trimmingCharacters(in: .whitespaces)
        let corto = String(limpio.drop { $0 == "." }.prefix(60)).trimmingCharacters(in: .whitespaces)
        return corto.isEmpty ? "Preset" : corto
    }

    /// Los ficheros de preset de una carpeta, con sus subcarpetas, en orden.
    private static func dentro(_ dir: URL) -> [URL] {
        let e = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])
        return (e?.compactMap { $0 as? URL } ?? []).filter { extensiones.contains($0.pathExtension.lowercased()) }
            .sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
    }

    /// Los presets de la carpeta, por grupo y nombre, y los ficheros que no se pudieron leer.
    public func lista() -> (presets: [PresetLightroom], fallos: [String]) {
        var out: [PresetLightroom] = [], fallos: [String] = []
        let base = url.standardizedFileURL.path + "/"
        for f in Self.dentro(url) {
            do {
                let l = try Self.leer(f)
                // Puesto a mano en la carpeta: no es de revelado, y callarlo sería perderlo.
                if l.deMascara {
                    fallos.append("«\(f.lastPathComponent)» lleva ajustes de máscara: entra con «Importar presets…»")
                    continue
                }
                let ruta = f.standardizedFileURL.path
                let carpeta = f.deletingLastPathComponent().standardizedFileURL.path + "/" == base ? Self.sinGrupo : f.deletingLastPathComponent().lastPathComponent
                out.append(PresetLightroom(id: "lr:" + (ruta.hasPrefix(base) ? String(ruta.dropFirst(base.count)) : ruta), nombre: l.nombre,
                                           grupo: l.grupo ?? carpeta, ajustes: l.ajustes, perdido: l.perdido))
            } catch { fallos.append(Self.dicho(error)) }
        }
        out.sort { a, b in
            let g = a.grupo.localizedStandardCompare(b.grupo)
            return g == .orderedSame ? a.nombre.localizedStandardCompare(b.nombre) == .orderedAscending : g == .orderedAscending
        }
        return (out, fallos)
    }

    /// Lo que pasó al importar.
    public struct Informe: Equatable, Sendable {
        public var nuevos: [String] = []
        public var yaEstaban: [String] = []
        /// Lo que no se trajo de cada preset, por su nombre.
        public var perdido: [String: [String]] = [:]
        public var fallos: [String] = []
        /// Los que son de una máscara y no de la foto (DT144): no van a la carpeta, sino a la biblioteca.
        public var deMascara: [DeMascara] = []
        public init() {}
    }

    /// Unos ajustes de máscara leídos de un fichero, con los nombres del motor, y la carpeta en que saldrán.
    public struct DeMascara: Equatable, Sendable {
        public let nombre: String
        public let carpeta: String
        public let ajustes: [String: Double]
    }

    /// Importa ficheros y carpetas enteras: cada preset se lee y, si se entiende, se copia a la carpeta de su grupo (el suyo,
    /// o el nombre de la carpeta de la que viene). De una foto se guarda un `.xmp` con sus ajustes, no la foto.
    public func importar(_ urls: [URL]) -> Informe {
        var r = Informe()
        var ficheros: [(URL, String?)] = []
        for u in urls {
            var dir: ObjCBool = false
            if FileManager.default.fileExists(atPath: u.path, isDirectory: &dir), dir.boolValue {
                let hay = Self.dentro(u)
                if hay.isEmpty { r.fallos.append("«\(u.lastPathComponent)» no tiene presets .xmp ni .lrtemplate") }
                ficheros += hay.map { ($0, $0.deletingLastPathComponent().lastPathComponent) }
            } else { ficheros.append((u, nil)) }
        }
        for (f, carpeta) in ficheros {
            do {
                let l = try Self.leer(f)
                let grupo = l.grupo ?? carpeta ?? Self.sinGrupo
                if l.deMascara {
                    r.deMascara.append(DeMascara(nombre: l.nombre, carpeta: grupo, ajustes: try decodificar([String: Double].self, l.ajustes)))
                    if !l.perdido.isEmpty { r.perdido[l.nombre] = l.perdido }
                    continue
                }
                let foto = Self.fotos.contains(f.pathExtension.lowercased())
                let datos = foto ? Data(try PresetEscrito.de(.ajustes(l.ajustes), nombre: l.nombre, grupo: grupo).xmp.utf8) : try Data(contentsOf: f)
                let guardado = try guardar(datos, nombre: l.nombre, grupo: grupo, ext: foto ? "xmp" : f.pathExtension.lowercased())
                if guardado { r.nuevos.append(l.nombre) } else { r.yaEstaban.append(l.nombre) }
                if !l.perdido.isEmpty { r.perdido[l.nombre] = l.perdido }
            } catch { r.fallos.append(Self.dicho(error)) }
        }
        return r
    }

    /// Guarda un preset sin pisar otro: el mismo contenido no se repite, y otro con su nombre lleva un número.
    private func guardar(_ datos: Data, nombre: String, grupo: String, ext: String) throws -> Bool {
        let dir = url.appendingPathComponent(Self.nombreDeFichero(grupo), isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for n in 1... {
            let f = dir.appendingPathComponent(Self.nombreDeFichero(nombre) + (n == 1 ? "" : " \(n)")).appendingPathExtension(ext)
            if let hay = try? Data(contentsOf: f) {
                if hay == datos { return false }
                continue
            }
            // `withoutOverwriting`: si algo que no se pudo leer ocupa el nombre, es un error y no una pérdida.
            try datos.write(to: f, options: .withoutOverwriting)
            return true
        }
        return false
    }
}

extension DocumentoRevelado {
    /// El documento con los ajustes de un preset de Lightroom al `cantidad` por ciento (0–200), como un preset de fábrica.
    public func conAjustes(_ ajustes: String, cantidad: Double) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_with_settings(texto, ajustes, cantidad, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }
}
