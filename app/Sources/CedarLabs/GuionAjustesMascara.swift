import AppKit
import CedarKit

/// Los ajustes de máscara guardados y el orden de las máscaras (T071, DT141), por la app: se guardan en una foto y se ponen en otra, con
/// otra forma, y la vista es la de moverlos a mano.
extension Guion {
    func ajustesMascaraT071(_ m: Modelo, _ urls: [URL]) async {
        let fotos = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent } }
        guard fotos.count == 2 else { return exige(false, "ajustes guardados: entran \(fotos.count) fotos") }
        let (espacio, desplegadas, mas, habia) = (m.espacio, m.desplegadas, m.masDesplegadas, m.ajustesGuardados)
        defer { (m.espacio, m.desplegadas, m.masDesplegadas) = (espacio, desplegadas, mas) }
        exige(habia.isEmpty, "ajustes guardados: la biblioteca del ensayo ya tenía \(habia.map(\.nombre))")
        func abrir(_ f: Foto) async {
            m.espacio = .darkroom
            await m.seleccionar(f.id)
            exige(await esperar(tope: 8) { m.seleccion == f.id && m.editada != nil && m.revelado != nil } != nil, "ajustes guardados: \(f.nombre) no se abre")
            (m.desplegadas, m.masDesplegadas) = ([Modelo.seccionMascaras], [])
            await finDeEvento("ajustes guardados, abierta")
        }
        func menu(_ titulo: String) -> NSPopUpButton? { controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title == titulo } }
        func elegir(_ rotulo: String, _ ruta: [String]) async -> Bool {
            guard await esperar(tope: 4, { menu(rotulo) != nil }) != nil else { return false }
            _ = await asentado { menu(rotulo) }
            guard let e = menu(rotulo).map({ ElectorMenu($0, ruta: ruta) }) else { return false }
            let si = e.abrirYElegir()
            if !si { Guion.traza("ajustes guardados: \(ruta) no se elige: \(e.traza), \(e.vistas)") }
            await finDeEvento("ajustes guardados, \(ruta.last ?? "")")
            return si
        }
        /// La hoja: escribe el nombre, si lo pide, y pulsa. Si se queda abierta, devuelve lo que dice.
        func hoja(_ texto: String?, _ boton: String, seCierra: Bool = true) async -> String? {
            guard await esperar(tope: 4, { self.ventanaApp?.attachedSheet != nil }) != nil else { return "no sale la hoja" }
            if let texto {
                guard let c = camposHoja().first, teclear(c, texto) else { return "sin campo" }
                await finDeEvento("ajustes guardados, nombre")
            }
            _ = pulsar(boton, en: ventanaApp?.attachedSheet) { m.aceptarHojaMascara() }
            if !seCierra { return await esperar(tope: 3) { m.hojaMascara?.error != nil } != nil ? m.hojaMascara?.error : "sin error" }
            return await esperar(tope: 4) { m.hojaMascara == nil && self.ventanaApp?.attachedSheet == nil } != nil ? nil : "no se cierra: \(m.hojaMascara?.error ?? "-")"
        }
        func mover(_ v: [(String, Double)]) async {
            for (id, x) in v {
                guard let c = m.controlesMascara.first(where: { $0.id == "mascara." + id }) else { exige(false, "ajustes guardados: sin \(id)"); continue }
                let desde = m.documento
                m.previsualizar(c, enseñado: x)
                m.confirmar(c, desde: desde)
                await finDeEvento("ajustes guardados, \(id)")
            }
        }
        let libre = "Ajustes guardados"

        // En la primera foto: a cero no hay nada que guardar; con ajustes, se guardan con su nombre.
        await abrir(fotos[0])
        m.anadirMascara("linear")
        await finDeEvento("ajustes guardados, máscara")
        exige(!(await elegir(libre, ["Guardar los de esta máscara…"])), "ajustes guardados: con todo a cero deja guardar")
        let cielo = [("exposure", -0.8), ("saturation", 25.0), ("clarity", 30.0)]
        await mover(cielo)
        exige(await elegir(libre, ["Guardar los de esta máscara…"]), "ajustes guardados: el menú no guarda")
        let vacio = await hoja("   ", "Guardar", seCierra: false)
        exige(vacio?.contains("nombre") == true, "ajustes guardados: un nombre vacío dice «\(vacio ?? "-")»")
        let mal = await hoja(" Cielo ", "Guardar")
        exige(mal == nil && m.ajustesGuardados.map(\.nombre) == ["Cielo"] && m.ajustesGuardados.first?.ajustes == Dictionary(uniqueKeysWithValues: cielo),
              "ajustes guardados: al guardar, \(mal ?? "bien"), \(m.ajustesGuardados)")
        exige(await esperar(tope: 3) { menu("Ajustes: Cielo") != nil } != nil, "ajustes guardados: el menú no dice cuáles están puestos")
        m.elegirControl("mascara.exposure", traer: true)
        try? await Task.sleep(for: .milliseconds(500))
        await capturar("80a_ajustes_guardados")
        m.elegirControl(nil)
        await mover([("exposure", -0.5)])
        exige(await esperar(tope: 3) { menu("Ajustes: Cielo") == nil && menu(libre) != nil } != nil, "ajustes guardados: con otro valor sigue diciendo «Cielo»")
        // Un nombre que ya está no pisa nada.
        exige(await elegir(libre, ["Guardar los de esta máscara…"]), "ajustes guardados: el menú no guarda otros")
        let repetido = await hoja("Cielo", "Guardar", seCierra: false)
        exige(repetido?.contains("Cielo") == true && m.ajustesGuardados.first?.ajustes["exposure"] == -0.8, "ajustes guardados: un nombre repetido dice «\(repetido ?? "-")»")
        let otros = await hoja("Suave", "Guardar")
        exige(otros == nil && m.ajustesGuardados.map(\.nombre) == ["Cielo", "Suave"], "ajustes guardados: \(otros ?? "bien"), \(m.ajustesGuardados.map(\.nombre))")

        // En la otra foto, con otra forma y algo ya movido: ponerlos es un paso, y la vista es la de hacerlo a mano.
        await abrir(fotos[1])
        m.anadirMascara("radial")
        await finDeEvento("ajustes guardados, la otra máscara")
        let conForma = m.documento, forma = m.mascara?.partes
        await mover(cielo)
        let aMano = m.documento
        guard let vistaAMano = bytes(await m.revelarAparte(aMano)), let sin = bytes(await m.revelarAparte(conForma)) else { return exige(false, "ajustes guardados: sin vista") }
        exige(sin != vistaAMano, "ajustes guardados: a mano no se ve nada")
        await mover([("exposure", 1), ("saturation", 0), ("clarity", 0), ("texture", 60)])
        let antes = m.documento
        exige(await elegir(libre, ["Cielo"]), "ajustes guardados: el menú no los pone")
        exige(await esperar(tope: 4) { m.documento == aMano } != nil && m.mascara?.partes == forma, "ajustes guardados: puestos, no son los de hacerlo a mano")
        exige(bytes(await m.revelarAparte(m.documento)) == vistaAMano, "ajustes guardados: la vista no es la de hacerlo a mano")
        exige(await esperar(tope: 3) { menu("Ajustes: Cielo") != nil } != nil, "ajustes guardados: puestos, el menú no lo dice")
        exige(undo?.undoActionName == "Ajustes «Cielo»", "ajustes guardados: el paso se llama «\(undo?.undoActionName ?? "-")»")
        undo?.undo()
        await finDeEvento("ajustes guardados, deshacer")
        exige(m.documento == antes, "ajustes guardados: no se deshace en un paso")

        // Cambiarlos por los de ésta, renombrarlos y eliminarlos; la foto donde se pusieron no cambia.
        exige(await elegir(libre, ["Cambiarlos por los de esta máscara", "Suave…"]), "ajustes guardados: el menú no los cambia")
        let cambio = await hoja(nil, "Cambiar")
        exige(cambio == nil && m.ajustesGuardados.last?.ajustes == ["exposure": 1, "texture": 60], "ajustes guardados: cambiados, \(cambio ?? "bien"), \(m.ajustesGuardados)")
        exige(await elegir("Ajustes: Suave", ["Renombrar", "Cielo…"]), "ajustes guardados: el menú no renombra")
        let nombre = await hoja("Nubes", "Guardar")
        exige(nombre == nil && m.ajustesGuardados.map(\.nombre) == ["Nubes", "Suave"], "ajustes guardados: renombrados, \(nombre ?? "bien"), \(m.ajustesGuardados.map(\.nombre))")
        exige(await elegir("Ajustes: Suave", ["Eliminar", "Suave…"]), "ajustes guardados: el menú no elimina")
        exige(await esperar(tope: 4) { self.ventanaApp?.attachedSheet != nil } != nil, "ajustes guardados: elimina sin preguntar")
        await capturar("80b_eliminar_ajustes")
        let fuera = await hoja(nil, "Eliminar")
        exige(fuera == nil && m.ajustesGuardados.map(\.nombre) == ["Nubes"] && m.documento == antes, "ajustes guardados: eliminados, \(fuera ?? "bien"), \(m.ajustesGuardados.map(\.nombre))")
        exige((try? m.biblioteca?.ajustesMascara().map(\.nombre)) == ["Nubes"], "ajustes guardados: en la biblioteca no están como en el menú")

        // Al elegir otra máscara, el menú dice los de ésa.
        m.anadirMascara("linear")
        await finDeEvento("ajustes guardados, la segunda")
        exige(await elegir(libre, ["Nubes"]), "ajustes guardados: no se ponen en la segunda")
        exige(await esperar(tope: 3) { menu("Ajustes: Nubes") != nil } != nil, "ajustes guardados: la segunda no dice «Nubes»")
        let segunda = m.mascaraElegida
        m.elegirMascara(m.mascaras.first?.id)
        exige(await esperar(tope: 3) { menu(libre) != nil && menu("Ajustes: Nubes") == nil } != nil, "ajustes guardados: al elegir la primera sigue diciendo «Nubes»")
        m.elegirMascara(segunda)
        exige(await esperar(tope: 3) { menu("Ajustes: Nubes") != nil } != nil, "ajustes guardados: al volver a la segunda no dice «Nubes»")

        // De qué color se ve dónde llega: el que se elija, a la vista, y se recuerda. Arriba, el degradado es entero.
        func arriba() -> NSColor? { m.editada.flatMap { NSBitmapImageRep(cgImage: $0).colorAt(x: $0.width / 2, y: $0.height / 20) }?.usingColorSpace(.sRGB) }
        let habiaColor = m.colorMascara
        m.verMascara = true
        exige(await esperar(tope: 5) { m.ultimoEncima == segunda.map { .mascara($0, .rojo) } } != nil, "color: de partida no es rojo (\(String(describing: m.ultimoEncima)))")
        try? await Task.sleep(for: .milliseconds(500))
        let roja = arriba()
        exige(await elegir("Rojo", ["Verde"]) && m.colorMascara == .verde, "color: el menú no lo cambia (\(m.colorMascara))")
        exige(await esperar(tope: 5) { arriba().map { v in roja.map { v.greenComponent > $0.greenComponent + 0.15 && v.redComponent < $0.redComponent - 0.15 } ?? false } ?? false } != nil,
              "color: en verde se ve \(String(describing: arriba())), y en rojo \(String(describing: roja))")
        exige(UserDefaults.standard.integer(forKey: Modelo.claveColorMascara) == ColorMascara.verde.rawValue, "color: no se guarda")
        await capturar("80c_mascara_en_verde")
        m.colorMascara = habiaColor
        m.verMascara = false
        exige(await esperar(tope: 5) { m.ultimoEncima == nil } != nil, "color: sin pedirlo se sigue viendo")

        // El orden: subir y bajar, en un paso, sin cambiar cuál está elegida; en los extremos, apagado.
        let orden = m.mascaras.map(\.id), elegida = m.mascaraElegida
        exige(orden.count == 2 && elegida == orden[1], "orden: \(orden), elegida \(String(describing: elegida))")
        /// Los menús de las filas no llevan título: son los que hay entre «Añadir máscara» y «Añadir a ésta», de arriba abajo.
        func acciones(_ fila: Int) -> NSPopUpButton? {
            func alto(_ v: NSView) -> CGFloat { v.convert(v.bounds, to: nil).midY }
            guard let arriba = menu("Añadir máscara").map(alto), let abajo = menu("Añadir a ésta").map(alto) else { return nil }
            let filas = controles().compactMap { $0 as? NSPopUpButton }.filter { $0.title.isEmpty && alto($0) < arriba && alto($0) > abajo }.sorted { alto($0) > alto($1) }
            return filas.count == m.mascaras.count && filas.indices.contains(fila) ? filas[fila] : nil
        }
        func accion(_ fila: Int, _ que: String) async -> Bool {
            _ = await asentado { acciones(fila) }
            guard let e = acciones(fila).map({ ElectorMenu($0, que) }) else { exige(false, "orden: la fila \(fila) no tiene menú"); return false }
            let si = e.abrirYElegir()
            await finDeEvento("orden, \(que)")
            return si
        }
        let primera = await accion(0, "Subir"), ultima = await accion(1, "Bajar")
        exige(!primera && !ultima && m.mascaras.map(\.id) == orden, "orden: en los extremos no está apagado")
        let subida = await accion(1, "Subir")
        exige(subida && m.mascaras.map(\.id) == orden.reversed() && m.mascaraElegida == elegida, "orden: subir da \(m.mascaras.map(\.id)), elegida \(String(describing: m.mascaraElegida))")
        exige(undo?.undoActionName == "Subir la máscara", "orden: el paso se llama «\(undo?.undoActionName ?? "-")»")
        let bajada = await accion(0, "Bajar")
        exige(bajada && m.mascaras.map(\.id) == orden, "orden: bajar da \(m.mascaras.map(\.id))")
        // Los de Lightroom y Camera Raw (DT144): una carpeta mezclada se reparte sola, salen en la suya, se ponen y se eliminan enteros.
        let pack = dir.appendingPathComponent("lightroom/Pack de retrato", isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: pack, withIntermediateDirectories: true)
            for (nombre, valores) in [("Ojos", "exposure2012 = 0.2, clarity2012 = 0.1, moire = 0.5"), ("Piel", "texture = -0.4, clarity2012 = -0.2")] {
                try Data("s = { title = \"\(nombre)\", type = \"LocalizedAdjustmentPreset\", value = { \(valores) } }".utf8)
                    .write(to: pack.appendingPathComponent(nombre + ".lrtemplate"))
            }
            try Data("s = { title = \"De la foto\", value = { settings = { Vibrance = 12 } } }".utf8).write(to: pack.appendingPathComponent("foto.lrtemplate"))
        } catch { exige(false, "de Lightroom: \(error)") }
        let deLaFoto = m.presetsImportados.count
        await m.importarPresets([pack])
        let dice = m.avisoVisible?.texto ?? "-"
        exige(dice.contains("Importado «De la foto»") && dice.contains("2 son para máscaras") && dice.contains("«Pack de retrato»") && dice.contains("Muaré"), "de Lightroom: dice «\(dice)»")
        exige(m.presetsImportados.count == deLaFoto + 1 && m.ajustesGuardados.filter { $0.carpeta == "Pack de retrato" }.map(\.nombre) == ["Ojos", "Piel"],
              "de Lightroom: entran \(m.ajustesGuardados.map(\.nombre))")
        await cerrarAviso(m)
        await m.importarPresets([pack])
        exige(m.avisoVisible?.texto.contains("3 ya estaban") == true && m.ajustesGuardados.count == 3, "de Lightroom: dos veces dice «\(m.avisoVisible?.texto ?? "-")»")
        await cerrarAviso(m)
        let antesDePiel = m.documento, rotulo = controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title.hasPrefix("Ajustes") }?.title ?? libre
        exige(await elegir(rotulo, ["Pack de retrato", "Piel"]), "de Lightroom: el menú de su carpeta no los pone")
        exige(await esperar(tope: 4) { m.ajustesDeLaElegida == ["texture": -40, "clarity": -20] } != nil, "de Lightroom: puestos, \(m.ajustesDeLaElegida)")
        exige(await esperar(tope: 3) { menu("Ajustes: Piel") != nil } != nil, "de Lightroom: el menú no dice cuáles están puestos")
        m.elegirControl("mascara.texture", traer: true)
        try? await Task.sleep(for: .milliseconds(500))
        await capturar("80d_de_lightroom")
        m.elegirControl(nil)
        exige(await elegir("Ajustes: Piel", ["Eliminar", "Pack de retrato", "La carpeta entera…"]), "de Lightroom: el menú no elimina la carpeta")
        exige(await esperar(tope: 4) { self.ventanaApp?.attachedSheet != nil } != nil && m.hojaMascara?.titulo.contains("los 2 que tiene") == true, "de Lightroom: pregunta «\(m.hojaMascara?.titulo ?? "-")»")
        await capturar("80e_eliminar_carpeta")
        let carpeta = await hoja(nil, "Eliminar")
        exige(carpeta == nil && m.ajustesGuardados.map(\.nombre) == ["Nubes"] && m.ajustesDeLaElegida == ["texture": -40, "clarity": -20], "de Lightroom: sin la carpeta, \(carpeta ?? "bien"), \(m.ajustesGuardados.map(\.nombre))")
        undo?.undo()
        await finDeEvento("de Lightroom, deshacer")
        exige(m.documento == antesDePiel, "de Lightroom: no se deshace en un paso")
        // Recoge lo suyo: el que era de la foto está en la carpeta de los presets, y otra sección cuenta los que hay.
        if let suyo = m.carpetaPresets?.url.appendingPathComponent("Pack de retrato") { try? FileManager.default.removeItem(at: suyo) }
        await m.cargarPresetsImportados()
        exige(m.presetsImportados.count == deLaFoto, "de Lightroom: el ensayo deja \(m.presetsImportados.map(\.nombre))")
        for g in m.ajustesGuardados { try? m.biblioteca?.borrarAjustesMascara(g.id) }
        m.recargarAjustesGuardados()
        paso("ajustes_mascara_t071", ["mascaras": m.mascaras.count])
    }
}
