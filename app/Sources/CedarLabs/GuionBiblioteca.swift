import AppKit
import CedarKit
import Foundation

/// La biblioteca que no se abre (T090), por la app: su hoja, recuperar una copia, empezar una vacía y volver a intentarlo. Con otra
/// biblioteca, en una carpeta temporal; al acabar vuelve la del guion.
extension Guion {
    func bibliotecaT090(_ m: Modelo) async {
        guard let deAntes = m.biblioteca?.ruta, let origen = m.fotos.first(where: { $0.nombre == "srgb_q90.jpg" }) else {
            return exige(false, "biblioteca: sin la del guion o la foto de partida")
        }
        let (elegida, espacio) = (m.seleccion, m.espacio)
        let fm = FileManager.default, carpeta = fm.temporaryDirectory.appendingPathComponent("t090-\(getpid())")
        let fichero = carpeta.appendingPathComponent("biblioteca.sqlite")
        func hoja() -> NSWindow? { ventanaApp?.attachedSheet }
        /// El lector se come alguna tilde («vacia»).
        func mismo(_ a: String, _ b: String) -> Bool { a.compare(b, options: [.diacriticInsensitive, .caseInsensitive]) == .orderedSame }
        /// La hoja de la biblioteca, con sus botones y lo que dice.
        func espera(_ que: String, botones: [String], dice: [String]) async {
            exige(await esperar(tope: 5) { m.problemaBiblioteca != nil && hoja() != nil } != nil, "biblioteca, \(que): no sale la hoja")
            try? await Task.sleep(for: .milliseconds(400))
            // Los botones de SwiftUI no dicen su título por AppKit: se leen.
            let hay = leido(hoja()?.contentView).map(\.texto)
            for b in ["Recuperar", "Empezar una vacía", "Volver a intentar", "Salir"] {
                exige(hay.contains { mismo($0, b) } == (botones + ["Salir"]).contains(b), "biblioteca, \(que): se lee \(hay)")
            }
            let texto = hay.joined(separator: " ")
            for d in dice { exige(texto.contains(d), "biblioteca, \(que): no se lee «\(d)» en «\(texto)»") }
            exige(m.hojaDelante, "biblioteca, \(que): las teclas de la foto siguen vivas detrás de la hoja")
        }
        func clicEn(_ b: String, _ que: String) {
            guard let h = hoja(), let v = h.contentView, let c = leido(v).first(where: { mismo($0.texto, b) })?.caja else {
                return exige(false, "biblioteca, \(que): sin «\(b)»")
            }
            clic(v.convert(NSPoint(x: c.midX, y: c.midY), to: nil), h)
        }
        func pulsa(_ b: String, _ que: String) async {
            clicEn(b, que)
            exige(await esperar(tope: 5) { m.problemaBiblioteca == nil } != nil, "biblioteca, \(que): \(m.problemaBiblioteca?.error ?? m.problemaBiblioteca?.mensaje ?? "-")")
        }
        await loQueSeLeeAlAbrir(m, deAntes)
        do {
            try fm.createDirectory(at: carpeta, withIntermediateDirectories: true)
            var urls: [URL] = []
            let base = try Data(contentsOf: URL(fileURLWithPath: origen.path))
            for k in 1...3 {
                let u = carpeta.appendingPathComponent("biblioteca_\(k).jpg")
                try (base + Data("t090-\(k)".utf8)).write(to: u)
                urls.append(u)
            }
            m.abrirBiblioteca(fichero.path)
            exige(m.problemaBiblioteca == nil && m.fotos.isEmpty && m.seleccion == nil, "biblioteca: la nueva no se abre vacía")
            await m.importar(Array(urls.prefix(2)))
            _ = await esperar(tope: 10) { m.editada != nil }
            // Unos ajustes de máscara (T071), que van y vienen con su biblioteca.
            _ = try m.biblioteca?.crearAjustesMascara("De ésta", ["exposure": 1])
            m.diaDeLaCopia = nil
            await m.copiarBibliotecaSiToca()
            let copias = try BibliotecaMotor.copias(de: fichero.path)
            exige(copias.count == 1 && copias.first?.photos == 2, "biblioteca: la copia de hoy es \(copias)")
            await m.importar([urls[2]])
            _ = await esperar(tope: 10) { m.editada != nil }

            // Dañada: a la mitad, con la app cerrada. Antes hay otra abierta, con fotos: no pueden quedarse a la vista.
            m.abrirBiblioteca(deAntes)
            exige(!m.fotos.isEmpty, "biblioteca: la del guion no tiene fotos")
            let mitad = try Data(contentsOf: fichero).prefix(40_000)
            try mitad.write(to: fichero)
            m.abrirBiblioteca(fichero.path)
            await espera("dañada", botones: ["Recuperar", "Empezar una vacía"], dice: ["dañada", "2 fotos", "tus ficheros siguen donde estaban"])
            exige(m.fotos.isEmpty && m.biblioteca == nil && m.ajustesGuardados.isEmpty, "biblioteca: dañada y con fotos, o con ajustes de máscara")
            await m.importar([urls[2]])
            exige(m.fotos.isEmpty && m.aviso?.contains("No hay biblioteca abierta") == true, "biblioteca: importar sin biblioteca dice «\(m.aviso ?? "-")»")
            m.aviso = nil
            await capturar("95_biblioteca_danada")
            await pulsa("Recuperar", "recuperar")
            exige(m.fotos.count == 2 && m.biblioteca != nil, "biblioteca: recuperada con \(m.fotos.count) fotos")
            exige(m.ajustesGuardados.map(\.nombre) == ["De ésta"], "biblioteca: al abrirla, los ajustes de máscara son \(m.ajustesGuardados.map(\.nombre))")
            exige(await esperar(tope: 4) { m.aviso?.contains("Se ha recuperado la copia") == true } != nil, "biblioteca: recuperar no lo dice")
            await cerrarAviso(m)
            let apartadas = try fm.contentsOfDirectory(at: carpeta, includingPropertiesForKeys: nil).filter { $0.lastPathComponent.contains(".apartada.") && $0.pathExtension == "sqlite" }
            exige(try apartadas.count == 1 && Data(contentsOf: apartadas[0]) == mitad, "biblioteca: la dañada no está aparte, tal cual")

            // Un solo dato cambiado, en una que SQLite da por buena (T091).
            m.abrirBiblioteca(deAntes)
            let sana = try Data(contentsOf: fichero)
            var tocada = sana
            while let r = tocada.range(of: Data("JPEG".utf8)) { tocada.replaceSubrange(r, with: Data("JPEF".utf8)) }
            exige(tocada != sana, "biblioteca: no hay dato que cambiar")
            try tocada.write(to: fichero)
            m.abrirBiblioteca(fichero.path)
            await espera("con un dato cambiado", botones: ["Recuperar", "Empezar una vacía"], dice: ["dañada", "una foto ya no es como"])  // «guardó» lo lee «quardó»
            exige(m.biblioteca == nil && (try? Data(contentsOf: fichero)) == tocada, "biblioteca: con un dato cambiado, se abre o se le escribe")
            try sana.write(to: fichero)
            m.abrirBiblioteca(fichero.path)
            exige(m.biblioteca != nil && m.fotos.count == 2, "biblioteca: con el dato en su sitio no se abre")

            // De una con ajustes de máscara a otra que no se abre: no se quedan a la vista.
            let rota = carpeta.appendingPathComponent("rota.sqlite")
            try Data("esto no es una biblioteca".utf8).write(to: rota)
            m.abrirBiblioteca(rota.path)
            exige(m.problemaBiblioteca != nil && m.ajustesGuardados.isEmpty, "biblioteca: en una que no se abre siguen los ajustes de máscara de la otra")

            // Otra cosa en su sitio, y empezar una vacía.
            m.abrirBiblioteca(carpeta.appendingPathComponent("otra.sqlite").path)
            try Data().write(to: fichero)
            m.abrirBiblioteca(fichero.path)
            await espera("de 0 bytes", botones: ["Recuperar", "Empezar una vacía"], dice: ["dañada", "2 fotos"])
            await pulsa("Empezar una vacía", "vacía")
            exige(m.fotos.isEmpty && m.biblioteca != nil, "biblioteca: la vacía tiene \(m.fotos.count) fotos")
            _ = await esperar(tope: 4) { m.aviso != nil }
            await cerrarAviso(m)

            // Sin permiso: no está dañada, así que no se ofrece cambiarla por otra.
            m.abrirBiblioteca(carpeta.appendingPathComponent("otra.sqlite").path)
            try fm.setAttributes([.posixPermissions: 0o444], ofItemAtPath: fichero.path)
            m.abrirBiblioteca(fichero.path)
            await espera("sin permiso", botones: ["Volver a intentar"], dice: ["No se puede abrir la biblioteca"])
            await capturar("96_biblioteca_sin_permiso")
            clicEn("Volver a intentar", "sin permiso")
            try? await Task.sleep(for: .milliseconds(500))
            exige(m.problemaBiblioteca != nil, "biblioteca: sin permiso, a la segunda se abre")
            try fm.setAttributes([.posixPermissions: 0o644], ofItemAtPath: fichero.path)
            await pulsa("Volver a intentar", "con permiso")
            paso("biblioteca_t090", ["apartadas": apartadas.map(\.lastPathComponent), "copia": copias.first?.titulo ?? "-"])
        } catch { exige(false, "biblioteca: \(error)") }
        _ = await esperar(tope: 4) { hoja() == nil }
        m.abrirBiblioteca(deAntes)
        exige(m.problemaBiblioteca == nil && m.ajustesGuardados.isEmpty, "biblioteca: la del guion no vuelve, o trae los ajustes de máscara de la otra")
        // Los números de foto se repiten de una biblioteca a otra: lo de la otra no puede quedarse en ésta.
        await miniaturasAlDia("volver a la biblioteca", m)
        try? fm.removeItem(at: carpeta)
        m.espacio = espacio
        await m.seleccionar(elegida)
        _ = await esperar(tope: 8) { m.editada != nil }
    }

    /// Corrida suelta: el negativo aún no tiene versión, y sin una nada sigue al carrete. En la corrida entera ya la tiene.
    func bibliotecaSuelta(_ m: Modelo) async {
        do {
            if let b = m.biblioteca, let f = m.fotos.first(where: { $0.nombre.hasPrefix("negativo") }), try b.versiones(foto: f.id).isEmpty,
               case let .proceso2(d) = try m.documentoDe(f.id) { try b.guardar(d, foto: f.id) }
        } catch { exige(false, "biblioteca: la versión del negativo: \(error)") }
        await conCopias(m, []) { _ in await bibliotecaT090(m) }
    }

    /// Todo lo que se ve de una biblioteca está desde que se abre, como al arrancar la app: sus recetas, los presets favoritos, y qué fotos
    /// siguen a un carrete que comparte su interpretación. Hasta el 24-dic salía sólo después de importar, mover o quitar algo.
    private func loQueSeLeeAlAbrir(_ m: Modelo, _ ruta: String) async {
        do {
            let b = try BibliotecaMotor(ruta: ruta)
            guard let f = m.fotos.first(where: { $0.nombre.hasPrefix("negativo") }), case let .proceso2(d) = try m.documentoDe(f.id) else {
                return exige(false, "biblioteca, al abrir: sin el negativo")
            }
            let receta = try b.crearRecetaRevelado("Al abrir", documento: d, grupos: ["light"])
            _ = try b.marcarPresetFavorito("cl.tri-x", true)
            let rollo = try b.crearCarrete(DatosCarrete(name: "Al abrir"))
            defer {
                try? b.borrarRecetaRevelado(receta.id)
                _ = try? b.marcarPresetFavorito("cl.tri-x", false)
                _ = try? b.colocar(foto: f.id, carrete: f.roll_id, numero: f.number)
                try? b.borrarCarrete(rollo.id)
            }
            _ = try b.colocar(foto: f.id, carrete: rollo.id, numero: 1)
            _ = try b.compartirInterpretacion(carrete: rollo.id, de: d)
            guard let v = try b.versiones(foto: f.id).first(where: \.current) else { return exige(false, "biblioteca, al abrir: el negativo no tiene versión") }
            _ = try b.seguirCarrete(version: v.id, true)
            let nuevo = Modelo(rutaBiblioteca: ruta)
            exige(nuevo.recetasRevelado.contains { $0.nombre == "Al abrir" }, "biblioteca, al abrir: las recetas propias son \(nuevo.recetasRevelado.map(\.nombre))")
            exige(nuevo.presetsFavoritos.contains("cl.tri-x"), "biblioteca, al abrir: los presets favoritos son \(nuevo.presetsFavoritos)")
            exige(nuevo.compartidas[rollo.id] != nil && nuevo.siguen[f.id] == true, "biblioteca, al abrir: el carrete comparte \(nuevo.compartidas), siguen \(nuevo.siguen)")
            paso("biblioteca_al_abrir", ["recetas": nuevo.recetasRevelado.count, "favoritos": nuevo.presetsFavoritos.count, "siguen": nuevo.siguen.count])
        } catch { exige(false, "biblioteca, al abrir: \(error)") }
    }
}
