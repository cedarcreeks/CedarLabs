import AppKit
import CedarKit
import Foundation

/// Editar mientras una foto se abre, o con su original sin encontrar (T090, 25-dic): hasta que está abierta, el revelado que hay en la mano es
/// el de la anterior, y lo que se pulse no puede guardarlo en ésta.
extension Guion {
    func abriendoConCopias(_ m: Modelo) async {
        await conCopias(m, [("abriendo_1.jpg", "srgb_q90.jpg"), ("abriendo_2.tif", "p3_16.tif"), ("abriendo_3.jpg", "srgb_q90.jpg")]) { await abriendoT090(m, $0) }
    }

    func abriendoT090(_ m: Modelo, _ urls: [URL]) async {
        guard let b = m.biblioteca, let w = ventanaApp, urls.count == 3 else { return exige(false, "abriendo: sin biblioteca, ventana o copias") }
        let ids = urls.compactMap { u in m.fotos.first { $0.path == u.path }?.id }
        guard ids.count == 3 else { return exige(false, "abriendo: se importaron \(ids.count) de 3") }
        // La que se deja, la que se abre, y otra elegida a la vez que ella.
        let (a, c, otra) = (ids[0], ids[1], ids[2])
        w.makeFirstResponder(nil)
        m.espacio = .darkroom

        /// Lo que hay guardado de una foto: su documento y cuántos pasos tiene.
        func guardado(_ id: Int64) -> (Documento?, Int) {
            let pasos = (try? b.versiones(foto: id))?.reduce(0) { $0 + ((try? b.historial(version: $1.id).count) ?? 0) } ?? -1
            return (try? m.documentoDe(id), pasos)
        }
        /// La primera, abierta y con un ajuste recién hecho, que se puede deshacer.
        func conUnAjuste(_ v: Double) async {
            await m.seleccionar(a)
            _ = await esperar(tope: 10) { m.seleccion == a && m.hayFoto && m.editada != nil }
            if case let .proceso2(r) = m.documento, let con = try? r.fijando("light.exposure", v) { m.confirmar(.proceso2(con), desde: m.documento, nombre: "Exposición") }
            await finDeEvento("abriendo, un ajuste")
        }
        var pasoDeA: PasoHistorial?
        let recetas = { ((try? b.recetasRevelado()) ?? []).map(\.id) }
        let habiaRecetas = recetas()
        let ordenes: [(que: String, hacer: @MainActor () -> Void)] = [
            ("girar", { m.ordenRecorte("photo.rotateLeft", nombre: "Girar a la izquierda") }),
            ("restablecer", { m.restablecer() }),
            ("deshacer", { m.undoManager?.undo() }),
            ("un deslizador", {
                guard case let .proceso2(r) = m.documento, let con = try? r.fijando("light.contrast", 30) else { return }
                m.confirmar(.proceso2(con), desde: m.documento, nombre: "Contraste")
            }),
            ("sincronizar", { m.sincronizar() }),
            ("versión nueva", {
                m.hojaVersion = BorradorVersion(foto: c, modo: .nueva, texto: "De otra")
                m.guardarHojaVersion()
                m.hojaVersion = nil
            }),
            ("volver a un paso", { if let p = pasoDeA { m.irAlPaso(p) } }),
            ("receta", {
                m.nombreReceta = "De otra \(UUID().uuidString.prefix(4))"
                m.guardarRecetaRevelado()
            }),
        ]
        var enCarrera = 0, malas: [String] = []
        for (k, o) in ordenes.enumerated() {
            await conUnAjuste(0.5 + Double(k) / 4)
            let antes = guardado(c), deA = guardado(a), deOtra = guardado(otra), v = (try? b.versiones(foto: a))?.first(where: \.current)?.id
            pasoDeA = v.flatMap { try? b.historial(version: $0) }?.first { !$0.current }
            m.elegidas = [c, otra]
            let t = Task { await m.seleccionar(c) }
            for _ in 0..<2000 where m.seleccion != c { await Task.yield() }
            if m.seleccion == c, !m.hayFoto { enCarrera += 1 }
            o.hacer()
            await t.value
            await finDeEvento("abriendo, \(o.que)")
            let despues = guardado(c)
            if despues != antes { malas.append("\(o.que) (de \(antes.1) a \(despues.1) pasos)") }
            if guardado(a) != deA { malas.append("\(o.que), en la de antes") }
            if guardado(otra) != deOtra { malas.append("\(o.que), en otra elegida") }
            if m.documento != despues.0 { malas.append("\(o.que): lo que se ve no es lo guardado") }
        }
        let deMas = recetas().filter { !habiaRecetas.contains($0) }
        if !deMas.isEmpty { malas.append("receta, con el revelado de otra") }
        for r in deMas { try? b.borrarRecetaRevelado(r) }
        exige(malas.isEmpty, "abriendo: con la foto a medio abrir, tocan lo guardado: \(malas.joined(separator: ", "))")
        exige(enCarrera == ordenes.count, "abriendo: sólo \(enCarrera) de \(ordenes.count) órdenes llegaron con la foto a medio abrir: no se ha probado nada")

        // Sin prisa: el original no está, y la foto no llega a abrirse. Por la app, con sus teclas y sus menús.
        let aparte = urls[1].deletingLastPathComponent().appendingPathComponent("aparte.\(urls[1].pathExtension)")
        do { try FileManager.default.moveItem(at: urls[1], to: aparte) } catch { return exige(false, "abriendo: \(error)") }
        await conUnAjuste(1.75)
        let antes = guardado(c), deA = guardado(a)
        await m.seleccionar(c)
        await finDeEvento("abriendo, sin original")
        exige(m.seleccion == c && !m.hayFoto, "abriendo: sin original, la foto se abrió")
        await capturar("90_sin_original")
        var sinOriginal: [String] = []
        for (que, hacer) in [
            ("⌘[", { self.tecla("[", 33, w, .command) }), ("⌘]", { self.tecla("]", 30, w, .command) }),
            ("⌘Z", { self.tecla("z", 6, w, .command) }), ("restablecer", { m.restablecer() }), ("girar", ordenes[0].hacer), ("deslizador", ordenes[3].hacer),
        ] as [(String, () -> Void)] {
            hacer()
            await finDeEvento("abriendo, \(que) sin original")
            if guardado(c) != antes { sinOriginal.append(que); break }
        }
        exige(sinOriginal.isEmpty, "abriendo: sin su original, \(sinOriginal.first ?? "") guarda en la foto el revelado de otra")
        exige(guardado(a) == deA, "abriendo: sin original, cambia la de antes")
        do { try FileManager.default.moveItem(at: aparte, to: urls[1]) } catch { exige(false, "abriendo: \(error)") }
        await m.seleccionar(c)
        _ = await esperar(tope: 10) { m.hayFoto && m.editada != nil }
        exige(m.documento == antes.0 || !sinOriginal.isEmpty, "abriendo: al volver el original, el revelado no es el que tenía")
        paso("abriendo", ["en_carrera": enCarrera, "ordenes": ordenes.count, "mal": malas.count + sinOriginal.count])
    }
}
