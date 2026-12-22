import AppKit
import CedarKit
import Foundation

/// Lo que se escribe en la hoja de un carrete (I13.3, E1): todo como texto, tal como lo teclea el fotógrafo; se convierte
/// al guardar, y un ISO que no es un número se dice en la hoja en vez de perderse.
struct BorradorCarrete: Identifiable, Equatable {
    /// El carrete que se edita; `nil` si es nuevo.
    let carrete: Int64?
    var nombre = ""
    var fabricante = ""
    var emulsion = ""
    var isoNominal = ""
    var isoExpuesto = ""
    var proceso = ""
    var fecha = ""
    var notas = ""
    /// Lo que el motor (o la conversión) no aceptó al guardar.
    var error: String?

    var id: String { carrete.map { "carrete-\($0)" } ?? "nuevo" }

    init() { carrete = nil }

    init(_ c: Carrete) {
        carrete = c.id
        nombre = c.name
        fabricante = c.manufacturer ?? ""
        emulsion = c.emulsion ?? ""
        isoNominal = c.iso_nominal.map(String.init) ?? ""
        isoExpuesto = c.iso_exposed.map(String.init) ?? ""
        proceso = c.process ?? ""
        fecha = c.shot_date ?? ""
        notas = c.notes ?? ""
    }

    /// Los datos para el motor. Un texto vacío es «no consta»; el motor quita los espacios de alrededor.
    func datos() throws -> DatosCarrete {
        func texto(_ s: String) -> String? { s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : s }
        func iso(_ s: String, _ cual: String) throws -> Int? {
            let t = s.trimmingCharacters(in: .whitespaces)
            if t.isEmpty { return nil }
            guard let n = Int(t), n >= 0 else {
                throw CedarError(codigo: 5, mensaje: "El ISO \(cual) tiene que ser un número entero («\(t)» no lo es)")
            }
            return n
        }
        return DatosCarrete(name: nombre, manufacturer: texto(fabricante), emulsion: texto(emulsion),
                            iso_nominal: try iso(isoNominal, "nominal"), iso_exposed: try iso(isoExpuesto, "de exposición"),
                            process: texto(proceso), shot_date: texto(fecha), notes: texto(notas))
    }
}

/// Studio: carretes y fotogramas (I13.3). Lo que cambia la organización se guarda en la biblioteca y después se vuelve a
/// leer de ella: lo que se ve es lo guardado.
extension Modelo {
    /// Vuelve a leer carretes y fotos de la biblioteca.
    func recargarBiblioteca() {
        guard let b = biblioteca else { return }
        do {
            carretes = try b.carretes()
            recetasRevelado = try b.recetasRevelado()
            presetsFavoritos = try b.presetsFavoritos()
            fotos = try b.fotos()
            var c: [Int64: String] = [:]
            for r in carretes {
                guard let j = try b.interpretacionCompartida(carrete: r.id) else { continue }
                let o = try? JSONSerialization.jsonObject(with: Data(j.utf8)) as? [String: Any]
                c[r.id] = (o?["material"] as? String) ?? "?"
            }
            compartidas = c
            var s: [Int64: Bool] = [:]
            for f in fotos where f.roll_id != nil {
                s[f.id] = try b.versiones(foto: f.id).first(where: \.current)?.follows_roll ?? false
            }
            siguen = s
        } catch { aviso = "No se pudo leer la biblioteca: \(error)" }
    }

    /// Las fotos de un carrete, por número; con `nil`, las sueltas, en el orden en que se importaron.
    func fotos(deCarrete c: Int64?) -> [Foto] {
        let f = fotos.filter { $0.roll_id == c }
        guard c != nil else { return f }
        return f.sorted { ($0.number ?? .max, $0.id) < ($1.number ?? .max, $1.id) }
    }

    func nuevoCarrete() { hojaCarrete = BorradorCarrete() }

    func editarCarrete(_ c: Carrete) { hojaCarrete = BorradorCarrete(c) }

    /// Guarda la hoja abierta: crea el carrete o lo cambia. Si el motor no lo acepta, la hoja sigue abierta y lo dice.
    @discardableResult
    func guardarHojaCarrete() -> Carrete? {
        guard let h = hojaCarrete, let b = biblioteca else { return nil }
        do {
            let d = try h.datos()
            let c = try h.carrete.map { try b.cambiarCarrete($0, d) } ?? b.crearCarrete(d)
            hojaCarrete = nil
            recargarBiblioteca()
            return c
        } catch {
            hojaCarrete?.error = "\(error)"
            return nil
        }
    }

    /// Borra el carrete ya confirmado: sus fotos quedan sueltas, con sus versiones (lo hace el motor).
    func borrarCarrete(_ c: Carrete) {
        carreteABorrar = nil
        guard let b = biblioteca else { return }
        do { try b.borrarCarrete(c.id) } catch { aviso = "No se pudo borrar el carrete «\(c.name)»: \(error)" }
        recargarBiblioteca()
    }
}

/// La hoja del número de un fotograma (E2): el número, como texto, en el carrete donde está.
struct BorradorNumero: Equatable {
    let foto: Int64
    let carrete: Int64
    var texto: String
    var error: String?
}

/// Fotogramas y selección (E2).
extension Modelo {
    /// El orden de Studio: cada carrete (como los da la biblioteca) con sus fotos por número, y después las sueltas.
    var ordenStudio: [Foto] { carretes.flatMap { fotos(deCarrete: $0.id) } + fotos(deCarrete: nil) }

    /// Las elegidas en el orden de Studio; si no hay, la activa.
    var fotosElegidas: [Foto] {
        let e = ordenStudio.filter { elegidas.contains($0.id) }
        return e.isEmpty ? (fotoSeleccionada.map { [$0] } ?? []) : e
    }

    /// Un clic en una miniatura de Studio. Solo: esa foto pasa a ser la activa y la única elegida. Con ⌘: se añade a las
    /// elegidas (y pasa a ser la activa) o se quita de ellas. Con ⇧: se eligen las de Studio desde la activa hasta ella.
    func pulsar(_ id: Foto.ID, _ mods: NSEvent.ModifierFlags) async {
        let orden = ordenStudio.map(\.id)
        if mods.contains(.shift), let a = seleccion, let i = orden.firstIndex(of: a), let j = orden.firstIndex(of: id) {
            elegidas = Set(orden[min(i, j)...max(i, j)])
            return
        }
        if mods.contains(.command) {
            if elegidas.contains(id) {
                guard elegidas.count > 1 else { return }
                elegidas.remove(id)
                if seleccion == id, let otra = orden.first(where: { elegidas.contains($0) }) { await seleccionar(otra) }
            } else {
                elegidas.insert(id)
                await seleccionar(id)
            }
            return
        }
        elegidas = [id]
        await seleccionar(id)
    }

    /// Mete las elegidas en un carrete, en el orden de Studio, con los números siguientes; con `nil`, las saca. Las que ya
    /// están donde se piden no cambian (ni de número).
    func moverElegidas(aCarrete c: Int64?) {
        guard let b = biblioteca else { return }
        var fallos: [String] = []
        for f in fotosElegidas where f.roll_id != c {
            do { _ = try b.colocar(foto: f.id, carrete: c) } catch { fallos.append("\(f.nombre): \(error)") }
        }
        recargarBiblioteca()
        if !fallos.isEmpty { aviso = "No se pudo mover: " + fallos.joined(separator: "; ") }
    }

    /// Si alguna de las elegidas está en un carrete (para «Sacar del carrete»).
    var algunaEnCarrete: Bool { fotosElegidas.contains { $0.roll_id != nil } }

    /// Abre la hoja del número de la foto activa, si está en un carrete.
    func pedirNumero() {
        guard let f = fotoSeleccionada, let r = f.roll_id else { return }
        hojaNumero = BorradorNumero(foto: f.id, carrete: r, texto: f.number.map(String.init) ?? "")
    }

    /// Cambia el número de la foto. Un número que no es un entero, o que ya tiene otro fotograma del carrete, se dice en
    /// la hoja y no cambia nada.
    func guardarNumero() {
        guard let h = hojaNumero, let b = biblioteca else { return }
        let t = h.texto.trimmingCharacters(in: .whitespaces)
        guard let n = Int64(t), n >= 0 else {
            hojaNumero?.error = "El número tiene que ser un entero desde 0 («\(t)» no lo es)"
            return
        }
        do {
            _ = try b.colocar(foto: h.foto, carrete: h.carrete, numero: n)
            hojaNumero = nil
            recargarBiblioteca()
        } catch { hojaNumero?.error = "\(error)" }
    }
}

/// El destino del deshacer de la biblioteca (DT034).
final class DeshacerBiblioteca: NSObject {}

/// Lo que cambió una sincronización en una foto: la versión que tocó, y su documento antes y después.
struct CambioSincronizado: Equatable {
    let foto: Int64
    let version: Int64?
    let antes: Documento
    let despues: Documento
}

/// Lo que hizo una sincronización: las que cambiaron, y las que no y por qué.
struct InformeSincronizacion: Equatable {
    var cambiadas: [Int64] = []
    var sinConversion: [String] = []
    var de01: [String] = []
    var fallos: [String] = []
    var saltadas: [String] = []
}

/// Sincronizar ajustes (E3): los grupos elegidos de la foto activa, pegados a la vez en las demás elegidas.
extension Modelo {
    var puedeSincronizar: Bool { revelado != nil && fotosElegidas.count > 1 }

    /// Abre la hoja de grupos de D3 en modo «Sincronizar».
    func pedirSincronizar() {
        guard puedeSincronizar else { return }
        sincronizando = true
        eligiendoGrupos = true
    }

    func cerrarHojaGrupos() {
        eligiendoGrupos = false
        sincronizando = false
        guardandoReceta = false
        errorReceta = nil
    }

    /// Pega en cada elegida (menos la activa) los grupos elegidos de la activa, como pegarle a ella sola (el `pegando` de
    /// D3), y lo guarda en su versión actual. Un solo paso de deshacer para todas, que no se pierde al cambiar de foto.
    func sincronizar() {
        cerrarHojaGrupos()
        guard case let .proceso2(origen) = documento, let b = biblioteca, let activa = seleccion else { return }
        let grupos = Modelo.grupos.map(\.id).filter { gruposElegidos.contains($0) }
        var informe = InformeSincronizacion(), cambios: [CambioSincronizado] = []
        for f in fotosElegidas where f.id != activa {
            do {
                let antes = try documentoDe(f.id)
                guard case let .proceso2(destino) = antes else {
                    informe.de01.append(f.nombre)
                    continue
                }
                let r = try destino.pegando(origen, grupos: grupos)
                if r.conversionSinPegar { informe.sinConversion.append(f.nombre) }
                let despues = Documento.proceso2(r.documento)
                guard despues != antes else { continue }
                try b.guardar(despues, foto: f.id)
                let version = try b.versiones(foto: f.id).first(where: \.current)?.id
                cambios.append(CambioSincronizado(foto: f.id, version: version, antes: antes, despues: despues))
                informe.cambiadas.append(f.id)
            } catch { informe.fallos.append("\(f.nombre): \(error)") }
        }
        recargarBiblioteca()
        rehacerMiniaturas(cambios.map(\.foto))
        let nombre = "Sincronizar ajustes"
        if !cambios.isEmpty { registrarSincronizacion(cambios, haciaAtras: true, nombre: nombre) }
        ultimaSincronizacion = informe
        avisarSincronizacion(informe, "sincronizó")
    }

    /// Registra en el `UndoManager` cómo deshacer (o rehacer) una sincronización. Su destino no es el modelo, cuyos pasos
    /// se vacían al cambiar de foto (DT008), sino el de la biblioteca.
    func registrarSincronizacion(_ cambios: [CambioSincronizado], haciaAtras: Bool, nombre: String) {
        undoManager?.registerUndo(withTarget: deshacerBiblioteca) { [weak self] _ in
            MainActor.assumeIsolated { self?.aplicarSincronizacion(cambios, haciaAtras: haciaAtras, nombre: nombre) }
        }
        undoManager?.setActionName(nombre)
    }

    /// Deshace (o rehace) una sincronización foto a foto, sólo donde la foto sigue en la misma versión y con el documento
    /// que dejó: lo que se editó después no se pisa, se salta y se dice.
    private func aplicarSincronizacion(_ cambios: [CambioSincronizado], haciaAtras: Bool, nombre: String) {
        var informe = InformeSincronizacion()
        for c in cambios {
            let (esperado, nuevo) = haciaAtras ? (c.despues, c.antes) : (c.antes, c.despues)
            let foto = fotos.first { $0.id == c.foto }
            guard let b = biblioteca, (try? b.versiones(foto: c.foto).first(where: \.current)?.id) == c.version,
                  (try? documentoDe(c.foto)) == esperado else {
                informe.saltadas.append(foto?.nombre ?? "la foto \(c.foto)")
                continue
            }
            do {
                try b.guardar(nuevo, foto: c.foto)
                informe.cambiadas.append(c.foto)
                if c.foto == seleccion { releerDocumento() }
            } catch { informe.fallos.append("\(foto?.nombre ?? "\(c.foto)"): \(error)") }
        }
        registrarSincronizacion(cambios, haciaAtras: !haciaAtras, nombre: nombre)
        recargarBiblioteca()
        rehacerMiniaturas(informe.cambiadas)
        ultimaSincronizacion = informe
        avisarSincronizacion(informe, haciaAtras ? "deshizo" : "rehízo", nombre)
    }

    /// También para aplicar una receta a varias (X7): `nombre` es el del paso de deshacer.
    func avisarSincronizacion(_ i: InformeSincronizacion, _ verbo: String, _ nombre: String = "Sincronizar ajustes") {
        var partes: [String] = []
        if !i.sinConversion.isEmpty {
            partes.append("La conversión del negativo no se pegó en \(i.sinConversion.joined(separator: ", ")): sólo entre fotos del mismo material.")
        }
        if !i.de01.isEmpty { partes.append("No se \(verbo) en \(i.de01.joined(separator: ", ")): su versión es de 0.1.") }
        if !i.saltadas.isEmpty {
            partes.append("No se \(verbo) en \(i.saltadas.joined(separator: ", ")): cambió después de «\(nombre)», y no se pisa.")
        }
        if !i.fallos.isEmpty { partes.append("Fallos: \(i.fallos.joined(separator: "; ")).") }
        if !partes.isEmpty { aviso = partes.joined(separator: " ") }
    }

    /// Las miniaturas de esas fotos se vuelven a revelar con su documento guardado (E6 las comprueba).
    func rehacerMiniaturas(_ ids: [Int64]) {
        for id in ids { miniaturas[id] = nil }
        cargarMiniaturas()
    }

    /// ⌘A fuera de un campo de texto: todas las fotos elegidas (la activa no cambia).
    func elegirTodas() {
        elegidas = Set(fotos.map(\.id))
        if let s = seleccion { elegidas.insert(s) }
    }
}

/// Un grupo de la barra lateral: un carrete con sus fotogramas por número, o las sueltas (E7, §7.1).
struct GrupoBarra: Identifiable, Equatable {
    let id: Int64?
    let titulo: String
    let fotos: [Foto]
}

/// La barra lateral por carretes y sincronizar por carrete (E7, §7.1 y §7.2).
extension Modelo {
    /// En el orden de Studio y de la tira: cada carrete (también vacío, como en Studio) y las sueltas al final. Sin carretes,
    /// un solo grupo, «Biblioteca».
    var gruposBarra: [GrupoBarra] {
        guard !carretes.isEmpty else { return [GrupoBarra(id: nil, titulo: "Biblioteca", fotos: fotos)] }
        var g = carretes.map { GrupoBarra(id: $0.id, titulo: $0.name, fotos: fotos(deCarrete: $0.id)) }
        let sueltas = fotos(deCarrete: nil)
        if !sueltas.isEmpty { g.append(GrupoBarra(id: nil, titulo: "Sueltas", fotos: sueltas)) }
        return g
    }

    /// «Elegir las del carrete»: todas las fotos del carrete de la activa, que sigue activa; así «Sincronizar ajustes…»
    /// llega al carrete entero (§7.2).
    func elegirLasDelCarrete() {
        guard let c = carreteDeLaActiva, let s = seleccion else { return }
        elegidas = Set(fotos(deCarrete: c.id).map(\.id)).union([s])
    }

    /// Lo mismo desde el «⋯» de un carrete en Studio: si la activa no es de ese carrete, pasa a serlo su primer fotograma.
    func elegirFotos(deCarrete c: Int64) async {
        let suyas = fotos(deCarrete: c)
        guard let primera = suyas.first else { return }
        if fotoSeleccionada?.roll_id != c { await seleccionar(primera.id) }
        elegirLasDelCarrete()
    }
}

/// La interpretación del carrete (E4, A4, DT023): el carrete comparte la de una foto, las que la siguen la toman, y una
/// excepción conserva la suya. Lo hace el motor; aquí, pedirlo y poner al día lo que se ve.
extension Modelo {
    var carreteDeLaActiva: Carrete? { fotoSeleccionada?.roll_id.flatMap { r in carretes.first { $0.id == r } } }
    var versionActual: VersionFoto? { versiones.first(where: \.current) }
    var carreteComparte: Bool { carreteDeLaActiva.map { compartidas[$0.id] != nil } ?? false }
    var activaSigueCarrete: Bool { versionActual?.follows_roll ?? false }
    var puedeCompartir: Bool { carreteDeLaActiva != nil && revelado != nil && versionActual != nil }

    /// El carrete pasa a compartir la interpretación de la foto activa, que la sigue; las demás que la seguían la toman.
    func compartirConCarrete() {
        guard puedeCompartir, let c = carreteDeLaActiva, let d = revelado, let v = versionActual, let b = biblioteca else { return }
        do {
            try b.compartirInterpretacion(carrete: c.id, de: d)
            try b.seguirCarrete(version: v.id, true)
        } catch { aviso = "No se pudo compartir la interpretación: \(error)" }
        trasCambiarCarrete(c.id)
    }

    /// La foto activa sigue la interpretación de su carrete (la toma ya) o pasa a excepción (conserva la que tiene).
    func seguirCarrete(_ sigue: Bool) {
        guard carreteComparte, let c = carreteDeLaActiva, let v = versionActual, let b = biblioteca else { return }
        do { try b.seguirCarrete(version: v.id, sigue) } catch { aviso = "No se pudo cambiar: \(error)" }
        trasCambiarCarrete(c.id)
    }

    /// El carrete deja de compartir: las que la seguían se quedan con la que tenían, como excepciones (nada cambia a la vista).
    func dejarDeCompartir() {
        guard carreteComparte, let c = carreteDeLaActiva, let b = biblioteca else { return }
        do { try b.compartirInterpretacion(carrete: c.id, de: nil) } catch { aviso = "No se pudo dejar de compartir: \(error)" }
        trasCambiarCarrete(c.id)
    }

    private func trasCambiarCarrete(_ c: Int64) {
        recargarBiblioteca()
        releerVersiones()
        releerDocumento()
        rehacerMiniaturas(fotos(deCarrete: c).map(\.id))
    }
}

extension Carrete {
    /// Los datos del carrete en una línea: lo que conste, en el orden en que se lee una caja de película.
    var resumen: String {
        var partes: [String] = []
        let pelicula = [manufacturer, emulsion].compactMap { $0 }.joined(separator: " ")
        if !pelicula.isEmpty { partes.append(pelicula) }
        switch (iso_nominal, iso_exposed) {
        case let (n?, e?) where n != e: partes.append("ISO \(n), expuesta a \(e)")
        case let (n?, _): partes.append("ISO \(n)")
        case let (nil, e?): partes.append("expuesta a ISO \(e)")
        default: break
        }
        if let process { partes.append(process) }
        if let shot_date { partes.append(shot_date) }
        return partes.joined(separator: " · ")
    }
}
