import AppKit
import CedarKit
import Foundation

/// B1 de la beta: el negativo color en la app, como lo usaría la persona. Importa el negativo color de prueba
/// (`engine/fixtures/negativo_color_16.tif`, que `verificar_app.sh` deja junto a los originales sin ponerlo en la lista) y,
/// con los menús de la ventana: el material «Negativo color (C-41)» (se mide), la película, «Avanzada», el aspecto y el
/// balance; «Medir» con su control segmentado (vuelve a medir); y el cuentagotas del gris con un clic de verdad en el
/// visor, cuyo documento tiene que ser el que da el motor para ese punto. Cada elección, un paso de deshacer que mueve la
/// imagen. La conversión la juzga la respuesta conocida del motor (`tests/negativo_color.rs`).
extension Guion {
    func negativoColorB1(_ m: Modelo, neg: Foto) async {
        let url = URL(fileURLWithPath: neg.path).deletingLastPathComponent().appendingPathComponent("negativo_color_16.tif")
        guard FileManager.default.fileExists(atPath: url.path) else {
            exige(false, "falta negativo_color_16.tif junto a los originales del guion")
            return
        }
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == "negativo_color_16.tif" }), m.seleccion == foto.id,
              let ses = try? SesionMotor(ruta: url.path) else {
            exige(false, "el negativo color no se importó o no quedó elegido (aviso: \(m.aviso ?? "-"))")
            return
        }
        m.espacio = .darkroom
        m.zoom(.ajustar)
        _ = await esperar { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        exige(await esperar { m.revelado?.material == "digital" } != nil, "el negativo color no empieza como digital de 0.2")
        var hechos: [String: Any] = [:]
        // El material, desde su menú.
        let material = await elegirEnMenu("Digital", "Negativo color (C-41)")
        exige(material, "el menú del material no ofrece «Negativo color (C-41)»")
        let medido = await esperar { m.revelado?.material == "negative_colour" && !m.midiendo
            && m.revelado?.json().contains("\"measured\":{") == true } != nil
        exige(medido, "elegir «Negativo color (C-41)» no lo midió (aviso: \(m.aviso ?? "-"))")
        await finDeEvento("material")
        exige(m.secciones.first?.id == "negativo"
              && m.secciones.flatMap(\.controles).contains { $0.id == "negative.temp" },
              "el negativo color sin su conversión o sin su temperatura en el inspector")
        hechos["material_por_el_menu"] = material && medido
        // La película, el aspecto y el balance, cada uno desde su menú: cambian el documento y la imagen.
        func eleccion(_ desde: String, _ hasta: String, _ clave: String, _ id: String,
                      _ valor: @escaping (EleccionesNegativo?) -> String?) async -> Bool {
            _ = await esperar { m.editada != nil }
            let img = bytes(m.editada)
            guard await elegirEnMenu(desde, hasta) else {
                exige(false, "no hay menú en «\(desde)» con «\(hasta)»")
                return false
            }
            let ok = await esperar { valor(m.revelado?.eleccionesNegativo) == id } != nil
            exige(ok, "elegir «\(hasta)» no dejó \(clave) = \(id) en el documento")
            await finDeEvento(clave)
            let mueve = await esperar { m.editada != nil && bytes(m.editada) != img } != nil
            exige(mueve, "«\(hasta)» no cambió la imagen")
            return ok && mueve
        }
        let inicial = m.documento
        hechos["pelicula"] = await eleccion("Estándar", "Portra 400", "preset", "Portra 400") { $0?.preset }
        m.cambiarAvanzado(true)
        await finDeEvento("avanzada")
        hechos["aspecto"] = await eleccion("Neutro", "Copia", "look", "print") { $0?.aspecto }
        hechos["balance"] = await eleccion("Como se escaneó", "Cálido", "wb", "warm") { $0?.balance }
        // «Medir», con su control segmentado: «Color de la escena» vuelve a medir.
        let medidaAntes = m.revelado
        let segmentoMedir = { self.controles().compactMap { $0 as? NSSegmentedControl }
            .first { $0.segmentCount == 2 && $0.label(forSegment: 1) == "Color de la escena" } }
        _ = await esperar(tope: 5) { segmentoMedir() != nil }
        if let seg = segmentoMedir() {
            seg.selectedSegment = 1
            seg.sendAction(seg.action, to: seg.target)
            let escena = await esperar { m.revelado?.eleccionesNegativo?.neutro == false && !m.midiendo } != nil
            exige(escena, "«Color de la escena» no cambió «Medir» (aviso: \(m.aviso ?? "-"))")
            await finDeEvento("medir")
            let delMotor = medidaAntes.flatMap { try? ses.conMedida(neutra: false, $0) }
            let igual = delMotor != nil && m.revelado == delMotor
            exige(igual, "«Color de la escena» no dejó el documento que da el motor al volver a medir")
            hechos["medir_por_el_control"] = escena && igual
        } else { exige(false, "no hay control segmentado de «Medir» con «Color de la escena»") }
        // El cuentagotas del gris, con un clic de verdad en el visor.
        let sinGris = m.revelado
        m.cuentagotasGris = true
        exige(await esperar(tope: 2) { self.lienzo()?.cuentagotas != nil } != nil, "con el cuentagotas del gris, el visor no lo sabe")
        let pulsado = clicEnVisor(0.62, 0.4) { !m.cuentagotasGris }
        exige(pulsado == nil, "no se pudo pulsar en el visor: \(pulsado ?? "")")
        let elegido = await esperar { m.revelado?.eleccionesNegativo?.gris != nil } != nil
        exige(elegido, "el clic del cuentagotas no eligió el gris (aviso: \(m.aviso ?? "-"))")
        await finDeEvento("gris")
        let delMotor = sinGris.flatMap { try? ses.elegirGris($0, x: 0.62, y: 0.4) }
        let igual = delMotor != nil && m.revelado == delMotor
        exige(igual, "el gris del clic no es el que da el motor en ese punto del visor")
        exige(!m.cuentagotasGris && self.lienzo()?.cuentagotas == nil, "el cuentagotas del gris sigue activo tras elegir")
        hechos["gris_del_clic_igual_al_motor"] = igual
        await capturar("17_negativo_color")
        hechos["virado"] = await viradoT095(m)
        // Ocho pasos de deshacer (los dos del virado, gris, medir, balance, aspecto, avanzada, película) vuelven al negativo recién medido.
        for _ in 0..<8 { m.undoManager?.undo() }
        exige(m.documento == inicial, "ocho deshacer no vuelven al negativo color recién medido")
        await miniaturasAlDia("negativo_color_b1", m)
        hechos["deshacer"] = m.documento == inicial
        paso("negativo_color_b1", hechos)
    }

    /// T095: el virado de la copia. El tono de las luces no actúa hasta que hay cantidad, y entonces cambia la foto; en «Simple», ninguno.
    /// Deja dos pasos de deshacer.
    private func viradoT095(_ m: Modelo) async -> Bool {
        let copia = m.secciones.first { $0.id == "copia" }
        guard let cantidad = copia?.controles.first(where: { $0.id == "negative.highlightAmount" }),
              let tono = copia?.controles.first(where: { $0.id == "negative.highlightHue" }) else { exige(false, "T095: sin el virado de la copia"); return false }
        (m.desplegadas, m.masDesplegadas) = (m.desplegadas.union(["copia"]), m.masDesplegadas.union(["copia"]))
        await finDeEvento("T095, desplegar")
        let apagado = !m.activo(tono) && m.activo(cantidad)
        var cambia = true
        for (c, v) in [(cantidad, 70.0), (tono, 220.0)] {
            _ = await esperar { m.editada != nil }
            let img = bytes(m.editada), doc = m.documento
            m.previsualizar(c, enseñado: v)
            m.confirmar(c, desde: doc)
            await finDeEvento("T095, \(c.nombre)")
            cambia = await esperar { m.editada != nil && self.bytes(m.editada) != img } != nil && cambia
        }
        let encendido = m.activo(tono)
        exige(apagado && encendido && cambia, "T095: el tono apagado sin cantidad \(apagado), encendido con ella \(encendido), la foto cambia \(cambia)")
        m.elegirControl(tono.id, traer: true)
        await finDeEvento("T095, a la vista")
        await capturar("95_virado_de_la_copia")
        m.elegirControl(nil)
        m.cambiarAvanzado(false)
        await finDeEvento("T095, simple")
        exige(!m.activo(tono) && !m.activo(cantidad), "T095: en «Simple» el virado parece que actúa")
        m.undoManager?.undo()
        await finDeEvento("T095, avanzada otra vez")
        return apagado && encendido && cambia
    }

    /// T041: un negativo con el portanegativos dentro. Al elegir el material se mide entero y el panel avisa de que cogió algo
    /// opaco; recortado a la película y con «Volver a medir el negativo», el aviso se va y la foto cambia. La medida
    /// la juzga el motor (`tests/medida_en_el_recorte.rs`).
    func portanegativosT041(_ m: Modelo) async {
        let url = dir.appendingPathComponent("portanegativos.tif")
        let (w, h) = (900, 600)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return exige(false, "no se pudo hacer el negativo de prueba") }
        for y in 0..<h {
            for x in 0..<w {
                // un cuarto opaco a la izquierda y, en la película, bandas verticales de densidad creciente
                let v = x < 225 ? 0 : 205 - 140 * Double((x - 225) / 75) / 8
                for c in 0..<3 { px[y * rep.bytesPerRow + x * 3 + c] = UInt8(v * [1, 0.72, 0.48][c]) }
            }
        }
        do { try rep.tiffRepresentation?.write(to: url) } catch { return exige(false, "\(error)") }
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == "portanegativos.tif" }), m.seleccion == foto.id else {
            return exige(false, "el negativo con portanegativos no se importó (aviso: \(m.aviso ?? "-"))")
        }
        m.espacio = .darkroom
        m.zoom(.ajustar)
        _ = await esperar { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar { m.revelado?.material == "digital" }
        exige(await elegirEnMenu("Digital", "Negativo color (C-41)"), "el menú del material no ofrece el negativo color")
        let avisa = await esperar { !m.midiendo && m.revelado?.eleccionesNegativo?.opaco == true } != nil
        exige(avisa, "con el portanegativos dentro, la medida no avisa")
        await finDeEvento("material T041")
        await capturar("17b_portanegativos_medido")
        m.ordenRecorte("crop.set", ["rect": [0.26, 0.0, 1.0, 1.0]], nombre: "Recorte")
        await finDeEvento("crop.set T041")
        exige(m.revelado?.eleccionesNegativo?.opaco == true, "recortar, sin volver a medir, quitó el aviso")
        let antes = bytes(m.editada)
        let botonAppKit = pulsar("Volver a medir el negativo", en: ventanaApp) { m.volverAMedir() }
        let limpio = await esperar { !m.midiendo && m.revelado?.eleccionesNegativo?.opaco == false } != nil
        exige(limpio, "recortado a la película y vuelto a medir, el aviso sigue (aviso: \(m.aviso ?? "-"))")
        let cambia = await esperar { m.editada != nil && bytes(m.editada) != antes } != nil
        exige(cambia, "volver a medir dentro del recorte no cambió la foto")
        await finDeEvento("medir T041")
        await capturar("17c_portanegativos_recortado")
        paso("portanegativos_t041", ["avisa": avisa, "vuelve_a_medir": limpio, "cambia_la_foto": cambia,
                                      "boton_de_appkit": botonAppKit])
    }

    /// Elige `hasta` en el menú desplegable de la ventana que enseña `desde`, abriéndolo de verdad. Espera a que el menú
    /// esté en la ventana: el modelo cambia antes de que SwiftUI dibuje la vista nueva (como D7 con el tono).
    func elegirEnMenu(_ desde: String, _ hasta: String) async -> Bool {
        // El mismo botón durante 100 ms: tras cambiar de foto, SwiftUI puede rehacer la fila en una pasada posterior, y el menú
        // que se abrió en la vieja se cierra solo sin elegir (22-dic, guion entero: cerrado a los 79 ms y el botón, fuera de la
        // ventana).
        var pop: NSPopUpButton?, desdeCuando = Date(), cambios = -1
        let quieto = await esperar(tope: 5) {
            let p = self.controles().compactMap { $0 as? NSPopUpButton }.first { $0.title == desde }
            if p !== pop {
                pop = p
                desdeCuando = Date()
                cambios += 1
            }
            return p != nil && Date().timeIntervalSince(desdeCuando) >= 0.1
        }
        if cambios > 0 { Guion.traza("el menú «\(desde)» se rehízo \(cambios) veces antes de quedarse quieto") }
        guard quieto != nil, let pop else {
            Guion.traza("sin menú «\(desde)»; hay \(controles().compactMap { ($0 as? NSPopUpButton)?.title })")
            return false
        }
        return ElectorMenu(pop, hasta).abrirYElegir()
    }
}
