import AppKit
import CedarKit

/// Retocar varias fotos a la vez (T085), por la app: la barra de Studio, sus teclas, igualar la exposición, pegar los ajustes de la foto
/// que se veía antes, y que cada gesto sea un paso de deshacer.
extension Guion {
    func variasT085(_ m: Modelo) async {
        guard let b = m.biblioteca, let w = ventanaApp else { return exige(false, "varias: sin biblioteca o sin ventana") }
        // La misma foto con la mitad y el doble de velocidad en sus datos, y otra sin datos.
        let fm = FileManager.default, dir = fm.temporaryDirectory.appendingPathComponent("cedar_varias_\(UUID().uuidString)")
        guard let originales = ficheros.first?.deletingLastPathComponent() else { return exige(false, "varias: sin originales") }
        var urls: [URL] = []
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            let camara = try Data(contentsOf: originales.appendingPathComponent("meta_camara.jpg"))
            guard let r = camara.range(of: Data([0, 0, 0, 1, 0, 0, 0, 250])) else { return exige(false, "varias: la foto de prueba no dice 1/250") }
            for (nombre, den) in [("rapida.jpg", [UInt8(1), 244]), ("lenta.jpg", [0, 125])] {
                var d = camara
                d.replaceSubrange((r.upperBound - 2)..<r.upperBound, with: den)
                urls.append(dir.appendingPathComponent(nombre))
                try d.write(to: urls.last!)
            }
            urls.append(dir.appendingPathComponent("sin_datos.jpg"))
            try fm.copyItem(at: originales.appendingPathComponent("srgb_q90.jpg"), to: urls.last!)
            // Con otra cola es otro fichero: la biblioteca ya puede tener el de prueba.
            let h = try FileHandle(forWritingTo: urls.last!)
            try h.seekToEnd()
            try h.write(contentsOf: Data("T085".utf8))
            try h.close()
        } catch { return exige(false, "varias: \(error)") }
        defer { try? fm.removeItem(at: dir) }
        await m.importar(urls)
        let ids = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent }?.id }
        guard ids.count == 3 else { return exige(false, "varias: entraron \(ids.count) de 3") }

        func revelado(_ id: Int64) -> DocumentoRevelado? { if case let .proceso2(d)? = try? m.documentoDe(id) { d } else { nil } }
        func exposicion() -> [Double] { ids.map { (try? revelado($0)?.valor("light.exposure")) ?? .nan } }
        func son(_ v: [Double], _ que: String) {
            exige(zip(exposicion(), v).allSatisfy { abs($0 - $1) < 1e-6 }, "varias, \(que): la exposición queda en \(exposicion()), y no en \(v)")
        }
        func abierta(_ id: Int64, _ que: String) async {
            exige(await esperar(tope: 5) { m.seleccion == id && m.editada != nil } != nil, "varias, \(que): no se abre")
        }
        func dicen(_ texto: String) -> Bool {
            func busca(_ x: Any, _ n: Int) -> Bool {
                guard n < 60, let a = x as? NSAccessibilityProtocol else { return false }
                if a.accessibilityLabel() == texto || a.accessibilityValue() as? String == texto { return true }
                return (a.accessibilityChildren() ?? []).contains { busca($0, n + 1) }
            }
            return busca(w, 0)
        }

        // Cada una con lo suyo: 0,5, −1 y 4,9.
        for (id, v) in zip(ids, [0.5, -1, 4.9]) {
            guard let f = m.fotos.first(where: { $0.id == id }), let d = try? revelado(id)?.fijando("light.exposure", v), (try? b.guardarAparte(d, en: f)) != nil else {
                return exige(false, "varias: no se pudo preparar")
            }
        }
        m.recargarBiblioteca()
        m.espacio = .studio
        w.makeFirstResponder(nil)
        await m.pulsar(ids[0], [])
        await abierta(ids[0], "la primera")
        await finDeEvento("una elegida")
        exige(!m.seRetocanVarias, "varias: con una elegida sale la barra")
        await m.pulsar(ids[1], .command)
        await m.pulsar(ids[2], .command)
        await m.pulsar(ids[0], .command)
        await m.pulsar(ids[0], .command)
        await finDeEvento("tres elegidas")
        await abierta(ids[0], "la activa de las tres")
        exige(m.seRetocanVarias && m.elegidas == Set(ids), "varias: elegidas \(m.elegidas)")

        // ⌥→ suma un tercio a cada una desde lo suyo; la que llega al tope se dice. Un paso.
        // Las miniaturas se hacen en segundo plano: sólo con la suya ya puesta se puede ver si el cambio la vacía.
        let llega = await esperar(tope: 15) { m.miniaturas[ids[0]] != nil }
        exige(llega != nil, "varias: la miniatura de la primera no llega en 15 s")
        Guion.traza("varias: la miniatura de la primera ha tardado \(llega ?? -1) s más")
        m.controlDeVarias = Modelo.sumables[0]
        await finDeEvento("exposición")
        let flecha = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        tecla(flecha, 124, w, [.option, .numericPad, .function])
        await finDeEvento("⌥→")
        son([0.5 + 1.0 / 3, -1 + 1.0 / 3, 5], "⌥→")
        exige(m.resumenDeVarias?.1.frase == "Exposición +⅓ en 3 · 1 al tope", "varias: la barra dice «\(m.resumenDeVarias?.1.frase ?? "-")»")
        exige(m.aviso == nil, "varias: sumar pone un aviso delante: \(m.aviso ?? "")")
        paso("varias_barra", ["elegidas_a_la_vista": dicen("3 elegidas"), "resumen_a_la_vista": dicen("Exposición +⅓ en 3 · 1 al tope")])
        exige(m.miniaturas[ids[0]] != nil, "varias: la miniatura se queda en blanco mientras llega la nueva (el revelado \((try? m.documentoDe(ids[0])) == nil ? "no " : "")se lee)")
        await miniaturasAlDia("varias", m, solo: Set(ids))
        await capturar("84_varias_studio")
        // Escribiendo en un campo, la tecla es del campo.
        let campo = NSTextView(frame: .zero)
        w.contentView?.addSubview(campo)
        w.makeFirstResponder(campo)
        tecla(flecha, 124, w, [.option, .numericPad, .function])
        await finDeEvento("⌥→ en un campo")
        son([0.5 + 1.0 / 3, -1 + 1.0 / 3, 5], "⌥→ en un campo de texto")
        w.makeFirstResponder(nil)
        campo.removeFromSuperview()
        exige(undo?.undoActionName == "Exposición +⅓", "varias: el paso es «\(undo?.undoActionName ?? "-")»")
        undo?.undo()
        await finDeEvento("deshecho")
        son([0.5, -1, 4.9], "⌘Z")
        undo?.redo()
        await finDeEvento("rehecho")
        son([0.5 + 1.0 / 3, -1 + 1.0 / 3, 5], "rehacer")
        undo?.undo()
        await finDeEvento("deshecho otra vez")

        // Igualar a la activa (1/500, a 0,5): la lenta (1/125) recogió dos pasos más, y se queda en −1,5. La que no lo dice, no cambia.
        exige(m.motivoSinIgualar == nil, "varias: no deja igualar: \(m.motivoSinIgualar ?? "")")
        m.igualarExposicion()
        exige(await esperar(tope: 10) { m.ultimaMedidaEnLote?.tarea.nombre == "Igualar la exposición" && m.medidaEnLote == nil } != nil, "varias: igualar no acaba")
        await finDeEvento("igualadas")
        son([0.5, -1.5, 4.9], "igualar")
        exige(m.aviso?.contains("sin_datos.jpg") == true && m.aviso?.contains("velocidad") == true, "varias: de la que no tiene datos dice «\(m.aviso ?? "-")»")
        await capturar("84_varias_igualar")
        m.aviso = nil
        await finDeEvento("sin aviso")
        undo?.undo()
        await finDeEvento("igualar, deshecho")
        son([0.5, -1, 4.9], "deshacer igualar")

        // Pegar lo de la que se veía antes: lo mismo que copiarlo de ella con los grupos marcados. En Darkroom, sólo en la que se ve.
        m.espacio = .darkroom
        await m.pulsar(ids[1], [])
        await abierta(ids[1], "la segunda")
        await finDeEvento("la segunda")
        exige(m.tituloPegarAnterior == "Pegar los de «rapida.jpg»", "varias: el menú dice «\(m.tituloPegarAnterior)»")
        let grupos = Modelo.grupos.map(\.id).filter(m.gruposElegidos.contains), antes = m.revelado
        let copiado = try? revelado(ids[1])?.pegando(revelado(ids[0])!, grupos: grupos).documento
        tecla("v", 9, w, [.command, .option])
        await finDeEvento("⌘⌥V")
        exige(m.revelado == copiado && copiado != nil && revelado(ids[1]) == copiado, "varias: ⌘⌥V no deja lo de la anterior")
        son([0.5, 0.5, 4.9], "pegar de la anterior")
        exige(undo?.undoActionName == "Pegar de «rapida.jpg»", "varias: el paso es «\(undo?.undoActionName ?? "-")»")
        await capturar("84_varias_pegar")
        undo?.undo()
        exige(m.revelado == antes, "varias: deshacer lo pegado no vuelve")
        await finDeEvento("pegado, deshecho")
        m.quitar(ids)
        exige(!m.fotos.contains { ids.contains($0.id) } && m.fotoAnterior.map { !ids.contains($0.id) } ?? true, "varias: la anterior, quitada, se sigue ofreciendo")
        await finDeEvento("quitadas")
    }
}
