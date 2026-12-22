import AppKit
import CedarKit
import Foundation

/// T055: las muestras de presets y recetas, por su ventana y como la usa la persona.
extension Guion {
    private func ventanaMuestras() -> NSWindow? { NSApp.windows.first { $0.title == "Muestras de presets y recetas" && $0.isVisible } }

    /// Un clic donde se lee ese texto en la ventana, con ella delante: en una lista, el primer clic en una ventana que no es la
    /// clave sólo la trae al frente (22-dic, medido: 16 de 16 con ella clave y 0 de 8 sin serlo).
    private func clicEn(_ texto: String, _ w: NSWindow) async -> Bool {
        w.makeKey()
        _ = await esperar(tope: 1) { w.isKeyWindow }
        guard let v = w.contentView, let c = leido(v).first(where: { $0.texto == texto })?.caja else { return false }
        clic(v.convert(NSPoint(x: c.midX, y: c.midY), to: nil), w)
        return true
    }

    /// Con la biblioteca vacía y ninguna foto abierta: todos de un vistazo, una receta con su ficha, y un preset de blanco y
    /// negro; la receta y la foto se eligen con el ratón.
    func muestrasT055(_ m: Modelo) async {
        let mm = m.muestras
        exige(m.fotos.isEmpty && !m.hayFoto, "T055: la biblioteca no está vacía (\(m.fotos.count))")
        await botonMuestras(m, "vacía")
        guard await esperar(tope: 5, { ventanaMuestras() != nil }) != nil, let w = ventanaMuestras(), let v = w.contentView else {
            exige(false, "T055: no se abrió la ventana de muestras")
            return
        }
        w.setContentSize(NSSize(width: 1180, height: 780))
        try? await Task.sleep(for: .seconds(1))
        let todos = leido(v).map(\.texto)
        // el primer grupo entero, en la lista y en la rejilla
        let primeros = Modelo.presets.map { p in p.de(p.grupos[0].id).map(\.nombre) } ?? []
        exige(!primeros.isEmpty && todos.contains("Original") && primeros.allSatisfy { x in todos.filter { $0 == x }.count == 2 },
              "T055: en «Todos de un vistazo» no se leen \(primeros) en la rejilla y en la lista: \(todos)")
        await capturar("55_todos", ventana: w)

        // la foto, con un clic en la cuarta de la tira de abajo; la receta, con uno en la lista
        let lista = v.convert(v.bounds, to: nil), x0 = mitadLista(v)
        clic(NSPoint(x: x0 + (lista.maxX - x0) * 3.5 / 6, y: 52), w)
        let foto = await esperar(tope: 3) { mm.foto.id == "mercado" } != nil
        exige(foto, "T055: el clic en la tira no cambió la foto (sigue «\(mm.foto.nombre)»)")
        let pulsada = await clicEn("Wes Anderson", w)
        let receta = await esperar(tope: 3) { mm.seleccion == .receta("fuji.wes-anderson") } != nil
        exige(pulsada && receta, "T055: el clic en la receta no la eligió (\(pulsada), \(String(describing: mm.seleccion)); ventana clave \(w.isKeyWindow), app activa \(NSApp.isActive))")
        let wes = EstiloMuestra.fabrica("cl.wes-anderson")
        let pintadas = await esperar(tope: 5) { mm.pintadas[wes]?.foto.id == "mercado" && mm.pintadas[.original]?.foto.id == "mercado" } != nil
        exige(pintadas && !iguales(mm.pintadas[wes]?.cg, mm.pintadas[.original]?.cg), "T055: no hay original y receta en grande (\(pintadas)), o son la misma imagen")
        try? await Task.sleep(for: .milliseconds(500))
        func plano(_ s: String) -> String { s.lowercased().filter { !$0.isWhitespace } }
        let ficha = plano(leido(v).map(\.texto).joined(separator: "|"))
        let r = Modelo.recetasCamara.first { $0.id == "fuji.wes-anderson" }
        let faltan = r?.ajustes.filter { !ficha.contains(plano($0.menu)) }.map(\.menu) ?? ["la receta"]
        exige(faltan.isEmpty, "T055: en la ficha de la cámara faltan \(faltan)")
        // nada se sale de la ventana: el título, arriba, y la tira, abajo
        let alto = v.window.map { $0.contentLayoutRect.height } ?? 0
        exige(v.bounds.height <= alto + 60 && leido(v).filter { $0.texto == "Wes Anderson" }.count >= 3,
              "T055: el contenido mide \(Int(v.bounds.height)) y la ventana \(Int(alto)), o no se lee el título de la receta")
        await capturar("55_receta", ventana: w)

        mm.seleccion = .preset("cl.tri-x")
        let bn = await esperar(tope: 5) { mm.pintadas[.fabrica("cl.tri-x")]?.foto.id == "mercado" } != nil
        exige(bn, "T055: el Tri-X no llegó")
        await capturar("55_trix", ventana: w)
        exige(mm.error == nil, "T055: \(mm.error ?? "")")
        w.close()
        mm.seleccion = .todos
        paso("muestras_t055", ["leidos": todos.count, "foto": foto, "receta": receta, "ajustes": (r?.ajustes.count ?? 0) - faltan.count, "bn": bn,
                               "dentro_del_paquete": FotoMuestra.carpeta.path.contains(".app/Contents/Resources/")])
        exige(FotoMuestra.carpeta.path.contains(".app/Contents/Resources/"), "T055: las muestras no salen del paquete: \(FotoMuestra.carpeta.path)")
    }

    /// La misma foto importada, con el preset puesto en el Darkroom, es lo que enseñó la ventana.
    func muestraIgualT055(_ m: Modelo) async {
        guard let muestra = FotoMuestra.todas.first(where: { $0.id == "mercado" }) else { return }
        let copia = dir.appendingPathComponent("mercado_t055.jpg")
        try? FileManager.default.copyItem(at: muestra.url, to: copia)
        await m.importar([copia])
        guard await esperar({ m.fotoSeleccionada?.nombre == "mercado_t055.jpg" && m.editada != nil }) != nil, let s = try? await Revelador.abrir(copia.path) else {
            exige(false, "T055: la muestra no se abrió en el Darkroom")
            return
        }
        s.usarGPU(Modelo.gpu)
        for (nombre, e) in [("el original", EstiloMuestra.original), ("Wes Anderson", .fabrica("cl.wes-anderson"))] {
            if case let .fabrica(id) = e { m.aplicarPreset(id); await finDeEvento("T055, \(nombre)") }
            let aqui = try? s.revelar(m.documento, ladoMayor: 960)
            exige(aqui != nil && iguales(aqui, m.muestras.pintadas[e]?.cg), "T055: \(nombre), en el Darkroom, no es lo que enseña la muestra")
        }
        paso("muestra_igual_t055", ["comparadas": 2])
    }

    /// El botón de la biblioteca que abre las muestras (T055): se lee en la ventana, y abre.
    /// Deja la app donde estaba: los pasos siguientes cuentan con ello.
    private func botonMuestras(_ m: Modelo, _ biblioteca: String) async {
        let antes = m.espacio
        m.espacio = .studio
        defer { m.espacio = antes }
        let titulo = "Presets y recetas"
        let visto = await esperar(tope: 5) { leido(ventanaApp?.contentView).contains { $0.texto.hasPrefix(titulo) } } != nil
        exige(visto, "T055: con la biblioteca \(biblioteca) no se lee «\(titulo)…»")
        paso("boton_muestras_\(biblioteca)", ["visto": visto, "por_appkit": pulsar(titulo + "…", en: ventanaApp) { m.abrirMuestras() }])
    }

    /// T018: una foto que la cámara guardó tumbada (orientación 6) entra derecha, en grande y en la miniatura; «Restablecer»
    /// la deja derecha, también si se había girado a mano; y se exporta derecha, sin decir que haya que girarla.
    func verticalT018(_ m: Modelo) async {
        let copia = dir.appendingPathComponent("vertical_t018.jpg")
        guard let muestra = FotoMuestra.todas.first(where: { $0.id == "mercado" }), let o = CGImageSourceCreateWithURL(muestra.url as CFURL, nil),
              let d = CGImageDestinationCreateWithURL(copia as CFURL, "public.jpeg" as CFString, 1, nil) else { return exige(false, "T018: sin foto de prueba") }
        CGImageDestinationAddImageFromSource(d, o, 0, [kCGImagePropertyOrientation: 6] as CFDictionary)
        exige(CGImageDestinationFinalize(d), "T018: la foto de prueba no se escribió")
        await m.importar([copia])
        guard let f = m.fotos.first(where: { $0.nombre == "vertical_t018.jpg" }), await esperar({ m.seleccion == f.id && m.editada != nil }) != nil else {
            return exige(false, "T018: la vertical no se abrió (aviso: \(m.aviso ?? "-"))")
        }
        func derecha(_ i: CGImage?) -> Bool { i.map { $0.height * 2 == $0.width * 3 } ?? false }
        exige(derecha(m.editada) && m.restablecido, "T018: la vertical entra tumbada, o ya editada")
        let mini = await esperar(tope: 5) { m.miniaturas[f.id].map { abs(Double($0.height) / Double($0.width) - 1.5) < 0.02 } ?? false } != nil
        exige(mini, "T018: su miniatura sale tumbada: \(m.miniaturas[f.id].map { "\($0.width)×\($0.height)" } ?? "no hay")")
        m.ordenRecorte("photo.rotateRight", nombre: "Girar a la derecha")
        await finDeEvento("girar T018")
        exige(await esperar(tope: 5) { m.editada.map { $0.width > $0.height } ?? false } != nil && !m.restablecido, "T018: girarla a mano no la tumba")
        m.restablecer()
        await finDeEvento("restablecer T018")
        exige(await esperar(tope: 5) { derecha(m.editada) } != nil && m.restablecido, "T018: «Restablecer» no la deja derecha")
        let salida = dir.appendingPathComponent("vertical_t018_exportada.jpg")
        await m.exportar(formato: .jpeg(calidad: 90), a: salida)
        let p = CGImageSourceCreateWithURL(salida as CFURL, nil).flatMap { CGImageSourceCopyPropertiesAtIndex($0, 0, nil) as? [CFString: Any] }
        let (w, h, giro) = (p?[kCGImagePropertyPixelWidth] as? Int, p?[kCGImagePropertyPixelHeight] as? Int, p?[kCGImagePropertyOrientation] as? Int ?? 1)
        exige(w == 640 && h == 960 && giro == 1, "T018: exportada, \(w ?? 0)×\(h ?? 0) con orientación \(giro)")
        paso("vertical_t018", ["ancho": w ?? 0, "alto": h ?? 0])
        await botonMuestras(m, "con fotos")
        exige(await esperar(tope: 5) { ventanaMuestras() != nil } != nil, "T055: con fotos en la biblioteca, el botón no abre las muestras")
        ventanaMuestras()?.close()
    }

    /// Las capturas del README (`scripts/capturas_readme.sh`), con las fotos de muestra, que son CC0.
    func capturasReadme(_ m: Modelo) async {
        let copias = FotoMuestra.todas.compactMap { f in
            let c = dir.appendingPathComponent(f.url.lastPathComponent)
            return (try? FileManager.default.copyItem(at: f.url, to: c)) == nil ? nil : c
        }
        await m.importar(copias)
        guard let f = m.fotos.first(where: { $0.nombre == "mercado.jpg" }) else { return exige(false, "README: sin fotos") }
        await m.seleccionar(f.id)
        _ = await esperar { m.fotoSeleccionada?.id == f.id && m.editada != nil }
        m.aplicarPreset("cl.wes-anderson")
        await finDeEvento("README")
        _ = await esperar(tope: 5) { m.fotos.allSatisfy { m.miniaturas[$0.id] != nil } }
        await capturar("readme_darkroom")

        // Elegidas por el modelo, sin clics: esto enseña la ventana, no la prueba, y así sale también con la app detrás.
        m.abrirMuestras()
        guard await esperar(tope: 5, { ventanaMuestras() != nil }) != nil, let w = ventanaMuestras() else { return exige(false, "README: sin ventana de muestras") }
        w.setContentSize(NSSize(width: 1180, height: 780))
        _ = await esperar(tope: 10) { Modelo.presets.map { p in p.grupos.allSatisfy { g in p.de(g.id).allSatisfy { m.muestras.pintadas[.fabrica($0.id)] != nil } } } ?? false }
        await capturar("readme_presets", ventana: w)
        if let f = FotoMuestra.todas.first(where: { $0.id == "mercado" }) { m.muestras.foto = f }
        m.muestras.seleccion = .receta("fuji.wes-anderson")
        let pintada = await esperar(tope: 5) { m.muestras.pintadas[.fabrica("cl.wes-anderson")]?.foto.id == "mercado" } != nil
        exige(pintada, "README: la receta no se pintó")
        await capturar("readme_receta", ventana: w)
        w.close()
        paso("readme", ["fotos": copias.count])
    }

    private func iguales(_ a: CGImage?, _ b: CGImage?) -> Bool {
        guard let a, let b, a.width == b.width, a.height == b.height, let x = a.dataProvider?.data as Data?, let y = b.dataProvider?.data as Data? else { return false }
        return x == y
    }

    /// Dónde acaba la lista de la izquierda, en la ventana: el borde de su vista de división.
    private func mitadLista(_ v: NSView) -> CGFloat {
        var pila = [v]
        while let x = pila.popLast() {
            if let s = x as? NSSplitView, let l = s.arrangedSubviews.first { return l.convert(l.bounds, to: nil).maxX }
            pila.append(contentsOf: x.subviews)
        }
        return 220
    }
}
