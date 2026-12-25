import Foundation

/// Quitar fotos de la biblioteca y volver a encontrar las que se movieron (T082, DT113). Ningún fichero se borra ni se toca: aquí
/// no hay ninguna orden que lo haga.
extension BibliotecaMotor {
    /// Quita varias, todas o ninguna, con sus versiones, sus marcas y sus notas; `devolver` las trae como estaban.
    public func quitar(fotos ids: [Int64]) throws { _ = try pedir("remove_frames", ["ids": ids]) }

    public func devolver(fotos ids: [Int64]) throws -> [Foto] { try decodificar([Foto].self, pedir("restore_frames", ["ids": ids])) }

    /// Si el fichero es el original de alguna de `ids`, por su contenido, ésa pasa a tenerlo ahí. `nil`, si no es de ninguna.
    public func trasladarAlguna(de ids: [Int64], a ruta: String) throws -> Foto? {
        let r = try pedir("relocate_any", ["ids": ids, "path": ruta])
        return r == "null" ? nil : try decodificar(Foto.self, r)
    }
}

extension Eleccion {
    /// Cómo queda al quitar fotos (`orden`, el de antes): si se va la activa, pasa a la primera que se ve después de ella; si no
    /// hay, a la última de antes; y si no queda ninguna a la vista, a ninguna.
    public func alQuitar(_ quitadas: Set<Int64>, orden: [Foto], filtro: FiltroFotos) -> Eleccion {
        var e = Eleccion(activa: activa, elegidas: elegidas.subtracting(quitadas))
        guard let a = activa, quitadas.contains(a) else { return e }
        let i = orden.firstIndex { $0.id == a } ?? orden.count
        func sirve(_ f: Foto) -> Bool { !quitadas.contains(f.id) && filtro.pasa(f) }
        e.activa = orden[i...].first(where: sirve)?.id ?? orden[..<i].last(where: sirve)?.id
        if let n = e.activa, !e.elegidas.contains(n) { e.elegidas = [n] }
        return e
    }
}

/// Lo que se dice de unas fotos que vuelven y no pudieron quedar como estaban (T082, Q5); `nil`, si todas quedaron igual. `seguian` y
/// `siguen`: si su versión actual sigue la interpretación del carrete, antes y ahora.
public func avisoAlDevolver(antes: [Foto], ahora: [Foto], seguian: Set<Int64>, siguen: Set<Int64>) -> String? {
    let nuevas = Dictionary(uniqueKeysWithValues: ahora.map { ($0.id, $0) })
    var sueltas: [String] = [], numeros: [String] = [], suya: [String] = []
    for a in antes {
        guard let n = nuevas[a.id] else { continue }
        if a.roll_id != nil, n.roll_id == nil {
            sueltas.append(a.nombre)
        } else {
            if a.number != n.number { numeros.append("\(a.nombre) (del \(a.number ?? 0) al \(n.number ?? 0))") }
            if seguian.contains(a.id), !siguen.contains(a.id) { suya.append(a.nombre) }
        }
    }
    var p: [String] = []
    if !sueltas.isEmpty { p.append("Su carrete ya no está, y quedan sueltas: \(sueltas.joined(separator: ", ")).") }
    if !numeros.isEmpty { p.append("Otra foto tiene ya su número, y cambian: \(numeros.joined(separator: ", ")).") }
    if !suya.isEmpty { p.append("Su carrete ya comparte otra interpretación, y siguen con la que tenían: \(suya.joined(separator: ", ")).") }
    return p.isEmpty ? nil : p.joined(separator: " ")
}

/// Lo que se encontró al buscar en una carpeta los originales que faltan.
public struct BusquedaOriginales: Sendable, Equatable {
    public var encontradas: [Foto] = []
    /// Ficheros que se vieron en la carpeta.
    public var vistos = 0
    /// De ellos, los que se leyeron: miden lo mismo que alguna de las que faltan.
    public var leidos = 0
    /// Lo que no se pudo abrir.
    public var ilegibles: [String] = []
    public var parada = false
    public init() {}
}

/// Los originales que ya no están donde estaban (T082, Q7 y Q9).
public enum OriginalesQueFaltan {
    /// Las fotos cuyo fichero no está. Mira el disco: fuera del hilo de la ventana.
    public static func faltan(_ fotos: [Foto]) -> Set<Int64> {
        Set(fotos.lazy.filter { !FileManager.default.fileExists(atPath: $0.path) }.map(\.id))
    }

    /// Busca en una carpeta, y en las de dentro, los originales de `faltan`, también con otro nombre. Un fichero sólo se lee si mide
    /// lo mismo que alguno, y una vez; empieza por los que se llaman igual. `avance` recibe los ficheros vistos; `parar` se pregunta
    /// antes de cada uno.
    public static func buscar(_ faltan: [Foto], en carpeta: URL, biblioteca: BibliotecaMotor, avance: (Int) -> Void = { _ in },
                              parar: () -> Bool = { false }) -> BusquedaOriginales {
        var b = BusquedaOriginales()
        var pendientes = faltan
        let medidas = Set(faltan.map(\.photo.file_bytes)), nombres = Set(faltan.map { $0.nombre.lowercased() })
        var ilegibles: [String] = []
        let claves: [URLResourceKey] = [.isRegularFileKey, .fileSizeKey]
        guard let e = FileManager.default.enumerator(at: carpeta, includingPropertiesForKeys: claves, options: [.skipsHiddenFiles, .skipsPackageDescendants],
                                                     errorHandler: { u, _ in ilegibles.append(u.path); return true }) else { return b }
        var candidatos: [(suyo: Bool, ruta: String)] = []
        for case let u as URL in e {
            if parar() { b.parada = true; return b }
            guard let v = try? u.resourceValues(forKeys: Set(claves)), v.isRegularFile == true else { continue }
            b.vistos += 1
            if b.vistos % 256 == 0 { avance(b.vistos) }
            if let n = v.fileSize, medidas.contains(n) { candidatos.append((nombres.contains(u.lastPathComponent.lowercased()), u.path)) }
        }
        avance(b.vistos)
        candidatos.sort { ($0.suyo ? 0 : 1, $0.ruta) < ($1.suyo ? 0 : 1, $1.ruta) }
        for c in candidatos {
            if pendientes.isEmpty { break }
            if parar() { b.parada = true; break }
            b.leidos += 1
            do {
                guard let f = try biblioteca.trasladarAlguna(de: pendientes.map(\.id), a: c.ruta) else { continue }
                b.encontradas.append(f)
                pendientes.removeAll { $0.id == f.id }
            } catch { ilegibles.append(c.ruta) }
        }
        b.ilegibles = ilegibles
        return b
    }
}

/// En los demás discos (T101): la misma ruta, en otro.
extension OriginalesQueFaltan {
    /// Los discos conectados que se ven en el Finder, el del Mac incluido.
    public static func discos() -> [URL] {
        FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: nil, options: [.skipHiddenVolumes]) ?? []
    }

    /// Por dónde empieza una ruta en su disco (`/Volumes/<nombre>`, esté o no conectado, o `/`) y lo que sigue.
    public static func partida(_ ruta: String) -> (raiz: String, resto: String)? {
        guard ruta.hasPrefix("/") else { return nil }
        let p = ruta.split(separator: "/", omittingEmptySubsequences: true)
        let deFuera = p.first == "Volumes"
        guard p.count > (deFuera ? 2 : 0) else { return nil }
        return (deFuera ? "/Volumes/\(p[1])" : "/", p.dropFirst(deFuera ? 2 : 0).joined(separator: "/"))
    }

    /// Busca cada una en su misma ruta de los `discos`, el suyo incluido por si ha vuelto. Un fichero sólo se lee si mide lo mismo, y sólo vale si es el mismo.
    public static func buscar(_ faltan: [Foto], enDiscos discos: [URL], biblioteca: BibliotecaMotor,
                              partida: (String) -> (raiz: String, resto: String)? = partida, avance: (Int) -> Void = { _ in }, parar: () -> Bool = { false }) -> BusquedaOriginales {
        var b = BusquedaOriginales()
        for f in faltan {
            if parar() { b.parada = true; break }
            guard let resto = partida(f.path)?.resto else { continue }
            for d in discos {
                let u = d.appendingPathComponent(resto)
                guard let v = try? u.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]), v.isRegularFile == true else { continue }
                b.vistos += 1
                avance(b.vistos)
                guard v.fileSize == f.photo.file_bytes else { continue }
                b.leidos += 1
                do {
                    if let suya = try biblioteca.trasladarAlguna(de: [f.id], a: u.path) {
                        b.encontradas.append(suya)
                        break
                    }
                } catch { b.ilegibles.append(u.path) }
            }
        }
        return b
    }
}

extension BusquedaOriginales {
    /// Lo que se dice tras mirar en los demás discos, que es otra búsqueda: la misma ruta, y no todas las carpetas.
    public func resumen(faltan: [Foto], enDiscos discos: [String]) -> String {
        let suyas = Set(encontradas.map(\.id)), quedan = faltan.filter { !suyas.contains($0.id) }
        let donde = discos.map { "«\($0)»" }.joined(separator: ", ")
        var p: [String] = []
        if quedan.isEmpty {
            p.append(faltan.count == 1 ? "Encontrada en \((encontradas[0].path as NSString).deletingLastPathComponent)." : "Encontradas las \(faltan.count) en los demás discos.")
        } else {
            let nombres = quedan.prefix(5).map(\.nombre).joined(separator: ", ") + (quedan.count > 5 ? " y \(quedan.count - 5) más" : "")
            p.append(encontradas.isEmpty ? "No está\(faltan.count == 1 ? "" : "n") en su misma carpeta en \(donde): \(nombres)." : "Encontradas \(encontradas.count) de \(faltan.count). Siguen faltando: \(nombres).")
            p.append(parada ? "La búsqueda se paró antes de acabar." : "Si cambiaron de carpeta, usa «Buscar…» y elige el disco: se reconocen por su contenido.")
        }
        if !ilegibles.isEmpty { p.append("No se pudo abrir: \(ilegibles.prefix(3).joined(separator: ", "))\(ilegibles.count > 3 ? " y \(ilegibles.count - 3) más" : "").") }
        return p.joined(separator: " ")
    }

    /// Lo que se dice al acabar; `faltan`, las que se buscaban.
    public func resumen(faltan: [Foto], en carpeta: String) -> String {
        let suyas = Set(encontradas.map(\.id)), quedan = faltan.filter { !suyas.contains($0.id) }
        var p: [String] = []
        if quedan.isEmpty {
            p.append(faltan.count == 1 ? "Encontrada en «\(carpeta)»." : "Encontradas las \(faltan.count) en «\(carpeta)».")
        } else {
            let nombres = quedan.prefix(5).map(\.nombre).joined(separator: ", ") + (quedan.count > 5 ? " y \(quedan.count - 5) más" : "")
            p.append(encontradas.isEmpty ? "No está\(faltan.count == 1 ? "" : "n") en «\(carpeta)»: \(nombres)." : "Encontradas \(encontradas.count) de \(faltan.count) en «\(carpeta)». Siguen faltando: \(nombres).")
            p.append(parada ? "La búsqueda se paró antes de acabar." : "Se ha\(vistos == 1 ? "" : "n") mirado \(vistos) fichero\(vistos == 1 ? "" : "s"), también dentro de sus carpetas; la foto se reconoce por su contenido, aunque tenga otro nombre.")
        }
        if !ilegibles.isEmpty { p.append("No se pudo abrir: \(ilegibles.prefix(3).joined(separator: ", "))\(ilegibles.count > 3 ? " y \(ilegibles.count - 3) más" : "").") }
        return p.joined(separator: " ")
    }
}
