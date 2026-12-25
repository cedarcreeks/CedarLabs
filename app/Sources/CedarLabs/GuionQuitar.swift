import AppKit
import CedarKit
import Foundation

/// Quitar fotos de la biblioteca y volver a encontrar las que se movieron (T082, 24-dic), por la app: la tecla, el menú, la pregunta, el
/// deshacer, y un original que se va a otra carpeta con otro nombre. Con ficheros propios, en una carpeta temporal.
extension Guion {
    func quitarT082(_ m: Modelo) async {
        guard let b = m.biblioteca, let w = ventanaApp, let origen = m.fotos.first(where: { $0.nombre == "srgb_q90.jpg" }) else {
            return exige(false, "quitar: sin biblioteca, ventana o la foto de partida")
        }
        let fm = FileManager.default, carpeta = fm.temporaryDirectory.appendingPathComponent("t082-\(getpid())"), otra = carpeta.appendingPathComponent("otra carpeta/dentro")
        var urls: [URL] = []
        do {
            try fm.createDirectory(at: otra, withIntermediateDirectories: true)
            let base = try Data(contentsOf: URL(fileURLWithPath: origen.path))
            for k in 1...4 {
                let u = carpeta.appendingPathComponent("quitar_\(k).jpg")
                try (base + Data("t082-\(k)".utf8)).write(to: u)
                urls.append(u)
            }
        } catch { return exige(false, "quitar: \(error)") }
        w.makeFirstResponder(nil)
        m.quitarFiltro()
        let deAntes = m.seleccion
        await m.importar(urls)
        _ = await esperar(tope: 10) { m.editada != nil && m.fotos.filter { $0.nombre.hasPrefix("quitar_") }.count == 4 }
        let ids = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent }?.id }
        defer {
            m.quitarPendiente = nil
            m.quitarFiltro()
            try? b.quitar(fotos: ids.filter { id in m.fotos.contains { $0.id == id } })
            m.recargarBiblioteca()
            try? fm.removeItem(at: carpeta)
        }
        guard ids.count == 4 else { return exige(false, "quitar: se importaron \(ids.count) de 4") }
        /// Las que hay en la biblioteca, leídas de ella y no del modelo.
        func hay() -> [Int64] { ((try? b.fotos()) ?? []).map(\.id).filter(ids.contains) }
        func enDisco() -> Bool { urls.allSatisfy { fm.fileExists(atPath: $0.path) } }
        func activa(_ id: Int64, _ que: String) async {
            exige(await esperar(tope: 8) { m.seleccion == id && m.editada != nil } != nil, "quitar: \(que): la activa es \(String(describing: m.seleccion)) y no \(id)")
        }
        func responder(_ boton: String, _ que: String, si no: () -> Void) async -> Bool {
            exige(await esperar(tope: 5) { self.ventanaApp?.attachedSheet != nil } != nil, "quitar: \(que): no salió la pregunta")
            await capturar("82_\(que)")
            let conBoton = pulsar(boton, en: ventanaApp?.attachedSheet, si: no)
            exige(await esperar(tope: 5) { m.quitarPendiente == nil && self.ventanaApp?.attachedSheet == nil } != nil, "quitar: \(que): «\(boton)» no cerró la pregunta")
            return conBoton
        }
        let menu = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Número del fotograma…" } == true }?.title ?? "-"
        let visibles = m.ordenStudio.map(\.id), trasDos = visibles.firstIndex(of: ids[1]).flatMap { i in visibles[(i + 1)...].first }

        // Con un trabajo propio, para ver que vuelve: la primera, revelada y puntuada.
        await m.seleccionar(ids[0])
        await activa(ids[0], "la primera")
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.revelado != nil }
        if case let .proceso2(r) = m.documento, let con = try? r.fijando("light.exposure", 0.75) { m.confirmar(.proceso2(con), desde: m.documento, nombre: "Exposición") }
        m.marcar(.estrellas(4))
        await finDeEvento("un trabajo")
        let suya = (try? b.fotos())?.first { $0.id == ids[0] }, documento = try? b.documento(foto: ids[0])

        // En Darkroom, ⌫ es de los puntos, las motas y las máscaras: no quita fotos.
        m.espacio = .darkroom
        await finDeEvento("Darkroom")
        tecla("\u{7F}", 51, w)
        exige(m.quitarPendiente == nil && hay() == ids, "quitar: ⌫ en Darkroom preguntó por \(String(describing: m.quitarPendiente))")

        // En Studio, ⌫ con dos elegidas: pregunta por las dos; «Cancelar» no hace nada.
        m.espacio = .studio
        await m.pulsar(ids[0], [])
        await activa(ids[0], "en Studio")
        await m.pulsar(ids[1], .shift)
        await finDeEvento("dos elegidas")
        w.makeFirstResponder(nil)
        tecla("\u{7F}", 51, w)
        exige(m.quitarPendiente?.fotos.map(\.id) == [ids[0], ids[1]] && m.quitarPendiente?.descartadas == false, "quitar: ⌫ preguntó por \(m.quitarPendiente?.fotos.map(\.id) ?? [])")
        let cancelar = await responder("Cancelar", "quitar_cancelar") { m.quitarPendiente = nil }
        exige(hay() == ids, "quitar: «Cancelar» dejó \(hay())")
        tecla("\u{7F}", 51, w)
        let quitar = await responder("Quitar las 2 fotos", "quitar_dos") { m.quitar([ids[0], ids[1]]) }
        await finDeEvento("quitar dos")
        exige(hay() == [ids[2], ids[3]] && enDisco(), "quitar: quedan \(hay()), y los ficheros \(enDisco() ? "están" : "NO están")")
        if let t = trasDos { await activa(t, "tras quitar dos, la siguiente") }
        exige(m.undoManager?.undoActionName == "Quitar 2 fotos", "quitar: el paso es «\(m.undoManager?.undoActionName ?? "-")»")

        // ⌘Z las trae con lo suyo; rehacer, otra vez fuera; y ⌘Z.
        m.undoManager?.undo()
        await finDeEvento("deshacer")
        exige(hay() == ids && (try? b.fotos())?.first { $0.id == ids[0] } == suya && (try? b.documento(foto: ids[0])) == documento, "quitar: ⌘Z no las dejó como estaban")
        await activa(ids[0], "al deshacer")
        exige(m.elegidas == [ids[0], ids[1]] && m.valorDocumento("light.exposure") == 0.75, "quitar: al deshacer, elegidas \(m.elegidas) y exposición \(String(describing: m.valorDocumento("light.exposure")))")
        m.undoManager?.redo()
        await finDeEvento("rehacer")
        exige(hay() == [ids[2], ids[3]], "quitar: rehacer deja \(hay())")
        m.undoManager?.undo()
        await finDeEvento("deshacer otra vez")
        exige(hay() == ids, "quitar: el segundo ⌘Z deja \(hay())")

        // «Quitar las descartadas (1)…», por el menú: sólo ésa, aunque haya otra elegida.
        _ = try? b.marcar([(ids[3], MarcasFoto(marca: .descartada))])
        m.recargarBiblioteca()
        let descartadas = m.descartadas.map(\.id)
        exige(await esperar(tope: 5) { self.activaEnMenus([menu, "Quitar las descartadas (\(descartadas.count))…"]) == true } != nil, "quitar: el menú no dice cuántas hay descartadas")
        if descartadas == [ids[3]] {
            exige(elegirEnMenus([menu, "Quitar las descartadas (1)…"]), "quitar: la opción de las descartadas no se puede usar")
            _ = await responder("Quitar la foto", "quitar_descartadas") { m.quitar(descartadas) }
            await finDeEvento("quitar las descartadas")
            exige(hay() == [ids[0], ids[1], ids[2]], "quitar: con las descartadas quedan \(hay())")
            m.undoManager?.undo()
            await finDeEvento("deshacer las descartadas")
            exige(hay() == ids, "quitar: las descartadas no volvieron: \(hay())")
        } else { exige(false, "quitar: descartadas, \(descartadas)") }

        // Al quitar la única que se ve no queda ninguna abierta; y al deshacer, vuelve a verse.
        _ = try? b.marcar([(ids[2], MarcasFoto(estrellas: 5))])
        m.recargarBiblioteca()
        m.filtro = FiltroFotos(estrellas: 5)
        if m.ordenVisible.map(\.id) == [ids[2]] {
            await m.seleccionar(ids[2])
            await activa(ids[2], "la única que se ve")
            m.quitar([ids[2]])
            await finDeEvento("quitar la única")
            exige(m.seleccion == nil && m.elegidas.isEmpty && !m.hayFoto && m.fotoSeleccionada == nil, "quitar: sin ninguna a la vista sigue abierta \(String(describing: m.seleccion))")
            m.espacio = .darkroom
            await finDeEvento("Darkroom vacío")
            await capturar("82_sin_foto")
            // Al volver a verse las demás, una queda abierta: Darkroom no se queda vacío con fotos a la vista (T090).
            exige(elegirEnMenus([menu, "Ver sólo", "Todas"]), "quitar: «Ver sólo ▸ Todas» no se puede usar")
            await finDeEvento("ver todas otra vez")
            if let primera = m.ordenVisible.first?.id { await activa(primera, "sin activa, al ver todas otra vez") } else { exige(false, "quitar: sin filtro no se ve ninguna") }
            exige(m.hayFoto && m.elegidas == Set([m.seleccion].compactMap { $0 }), "quitar: al verse otra vez, elegidas \(m.elegidas) y abierta \(m.hayFoto)")
            m.filtro = FiltroFotos(estrellas: 5)
            m.undoManager?.undo()
            await finDeEvento("deshacer la única")
            await activa(ids[2], "al deshacer la única")
        } else { exige(false, "quitar: con 5 estrellas se ven \(m.ordenVisible.map(\.id))") }
        m.quitarFiltro()

        // Q9 y Q7: un original se va a otra carpeta con otro nombre. Se ve en Studio y en el visor, y al buscarlo se vuelve a abrir.
        await m.seleccionar(ids[0])
        await activa(ids[0], "antes de moverla")
        let nueva = otra.appendingPathComponent("con otro nombre.jpg")
        do { try fm.moveItem(at: urls[0], to: nueva) } catch { return exige(false, "quitar: \(error)") }
        m.mirarOriginales()
        exige(await esperar(tope: 5) { m.faltan == [ids[0]] } != nil, "quitar: faltan \(m.faltan), y es \(ids[0])")
        await m.seleccionar(ids[1])
        await activa(ids[1], "una que sí está")
        await m.seleccionar(ids[0])
        await finDeEvento("abrir la que falta")
        exige(!m.hayFoto && m.aviso == nil && m.seleccion == ids[0], "quitar: al abrir la que falta, aviso «\(m.aviso ?? "ninguno")»")
        m.espacio = .darkroom
        await finDeEvento("Darkroom sin original")
        await capturar("82_falta_darkroom")
        m.espacio = .studio
        await finDeEvento("Studio sin original")
        await capturar("82_falta_studio")
        exige(activaEnMenus([menu, "Buscar los originales que faltan…"]) == true, "quitar: el menú no deja buscarla")
        m.buscarOriginales(en: carpeta.appendingPathComponent("otra carpeta", isDirectory: true))
        exige(await esperar(tope: 10) { m.busqueda == nil } != nil && m.ultimaBusqueda?.encontradas.map(\.id) == [ids[0]], "quitar: la búsqueda dio \(String(describing: m.ultimaBusqueda))")
        exige(m.aviso == "Encontrada en «otra carpeta».", "quitar: tras buscar dice «\(m.aviso ?? "nada")»")
        await cerrarAviso(m)
        await activa(ids[0], "la encontrada")
        exige(m.faltan.isEmpty && m.fotoSeleccionada?.nombre == "con otro nombre.jpg" && m.integridad == .intacto && m.valorDocumento("light.exposure") == 0.75, "quitar: encontrada, faltan \(m.faltan), «\(m.fotoSeleccionada?.nombre ?? "-")», \(String(describing: m.integridad))")

        // Vuelve sola si el fichero reaparece donde la biblioteca dice (un disco que se conecta).
        do { try fm.moveItem(at: nueva, to: urls[0]) } catch { return exige(false, "quitar: \(error)") }
        m.mirarOriginales()
        _ = await esperar(tope: 5) { m.faltan == [ids[0]] }
        await m.seleccionar(ids[0])
        exige(!m.hayFoto, "quitar: abrió una que no está")
        do { try fm.moveItem(at: urls[0], to: nueva) } catch { return exige(false, "quitar: \(error)") }
        m.mirarOriginales()
        await activa(ids[0], "al reaparecer su original")
        if let deAntes { await m.seleccionar(deAntes) }
        paso("quitar_t082", ["cancelar_appkit": cancelar, "quitar_appkit": quitar, "menu": menu])
    }
}
