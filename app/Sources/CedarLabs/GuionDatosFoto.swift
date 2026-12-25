import AppKit
import CedarKit

/// Los datos de la foto escritos a mano (T018), por el menú y la hoja: de una y de dos a la vez, lo que no vale, deshacer, y lo que sale
/// en el fichero y en su nombre.
extension Guion {
    func datosFotoT018(_ m: Modelo) async {
        await conCopias(m, [("datos_a.jpg", "meta_camara.jpg"), ("datos_b.jpg", "srgb_q90.jpg")]) { await datosDeLaFoto(m, $0) }
    }

    private func datosDeLaFoto(_ m: Modelo, _ urls: [URL]) async {
        guard let a = m.fotos.first(where: { $0.nombre == "datos_a.jpg" })?.id, let b = m.fotos.first(where: { $0.nombre == "datos_b.jpg" })?.id
        else { return exige(false, "datos: no están las copias") }
        func escrito(_ id: Int64) -> DatosFoto { m.fotos.first { $0.id == id }?.escrito ?? DatosFoto() }
        func hoja(_ titulo: String) async -> [NSTextField] {
            let menu = await esperar(tope: 3) { self.activaEnMenus(["Foto", titulo]) == true } != nil
            let pedida = menu && elegirEnMenus(["Foto", titulo])
            let abierta = await esperar(tope: 5) { m.edicionDatos != nil && self.camposHoja().count == 7 } != nil
            exige(pedida && abierta, "datos: «\(titulo)» en el menú \(menu), pedida \(pedida), hoja \(abierta) con \(camposHoja().count) campos")
            return camposHoja()
        }
        func guardar() async -> Bool {
            _ = pulsar("Guardar", en: ventanaApp?.attachedSheet) { m.guardarDatosFoto() }
            await finDeEvento("T018, guardar")
            return await esperar(tope: 3) { m.edicionDatos == nil && self.ventanaApp?.attachedSheet == nil } != nil
        }
        m.espacio = .darkroom
        await m.pulsar(a, [])
        exige(await esperar(tope: 10) { m.seleccion == a && m.toma?.camara == "Nikon FM2" } != nil, "datos: la foto no se abre: \(String(describing: m.toma?.camara))")
        var campos = await hoja("Datos de la foto…")
        guard campos.count == 7 else { return }
        exige(campos.allSatisfy { $0.stringValue.isEmpty }, "datos: la hoja empieza con \(campos.map(\.stringValue))")
        let pistas = campos.map { $0.placeholderString ?? $0.placeholderAttributedString?.string ?? "" }
        exige(pistas.contains("Nikon FM2 (del fichero)"), "datos: no dice la cámara del fichero: \(pistas)")
        await capturar("101_datos_vacia")
        // En el orden de la hoja: título, pie, fecha, cámara, objetivo, autor y derechos.
        for (c, s) in zip(campos, ["Playa al alba", "Con marea baja", "31/6/1987", "Olympus OM-1", "", "Ana", ""]) where !s.isEmpty { _ = teclear(c, s) }
        exige(await guardar() == false && m.edicionDatos?.borrador.error?.contains("31/6/1987") == true && escrito(a) == DatosFoto(),
              "datos: con el 31 de junio, «\(m.edicionDatos?.borrador.error ?? "nada")», guardado \(escrito(a))")
        let con = camposHoja().map { $0.placeholderString ?? $0.placeholderAttributedString?.string ?? "" }
        exige(!con.contains { $0.contains("Nikkor") } && pistas.contains { $0.contains("Nikkor") }, "datos: con otra cámara promete el objetivo del fichero: \(con)")
        await capturar("101_datos_fecha_mal")
        campos = camposHoja()
        if campos.count == 7 { _ = teclear(campos[2], "6/1987") }
        exige(await guardar(), "datos: con la fecha bien no se guarda: \(m.edicionDatos?.borrador.error ?? "-")")
        var suyo = DatosFoto()
        (suyo.title, suyo.caption, suyo.captured, suyo.camera, suyo.artist) = ("Playa al alba", "Con marea baja", "1987-06", "Olympus OM-1", "Ana")
        exige(escrito(a) == suyo && escrito(b) == DatosFoto(), "datos: quedan \(escrito(a)) y \(escrito(b))")
        exige(m.toma?.camara == "Olympus OM-1" && m.toma?.titulo == "Playa al alba" && m.toma?.exposicion == nil, "datos: el inspector sigue con \(String(describing: m.toma?.filas))")
        await capturar("101_datos_guardados")
        undo?.undo()
        await finDeEvento("T018, deshacer")
        exige(escrito(a) == DatosFoto() && m.toma?.camara == "Nikon FM2" && m.toma?.exposicion != nil, "datos: deshacer deja \(escrito(a)), \(String(describing: m.toma?.camara))")
        undo?.redo()
        await finDeEvento("T018, rehacer")
        exige(escrito(a) == suyo && m.toma?.camara == "Olympus OM-1", "datos: rehacer deja \(escrito(a))")

        // Al volver a abrirla, lo suyo y no lo del fichero.
        await m.pulsar(b, [])
        exige(await esperar(tope: 10) { m.seleccion == b && m.toma != nil && m.toma?.titulo == nil } != nil, "datos: la otra enseña \(String(describing: m.toma?.filas))")
        await m.pulsar(a, [])
        exige(await esperar(tope: 10) { m.seleccion == a && m.toma?.titulo == "Playa al alba" && m.toma?.camara == "Olympus OM-1" } != nil,
              "datos: al volver a abrirla dice \(String(describing: m.toma?.filas))")

        // Las dos a la vez, desde Studio: sólo cambia lo que se toca.
        m.espacio = .studio
        await m.pulsar(a, [])
        await m.pulsar(b, [.command])
        exige(await esperar(tope: 5) { m.elegidas == [a, b] } != nil, "datos: elegidas \(m.elegidas)")
        campos = await hoja("Datos de las 2 elegidas…")
        guard campos.count == 7 else { return }
        exige(m.edicionDatos?.borrador.distintos == [.titulo, .pie, .fecha, .camara, .autor], "datos: distintos \(String(describing: m.edicionDatos?.borrador.distintos))")
        await capturar("101_datos_dos")
        _ = teclear(campos[5], "Ana Ñíguez")
        exige(await guardar(), "datos: las dos no se guardan: \(m.edicionDatos?.borrador.error ?? "-")")
        suyo.artist = "Ana Ñíguez"
        exige(escrito(a) == suyo && escrito(b).artist == "Ana Ñíguez" && escrito(b).title == nil, "datos: de las dos quedan \(escrito(a)) y \(escrito(b))")

        // Y sale en el fichero y en su nombre, con el original como estaba.
        let salida = dir.appendingPathComponent("datos_salida")
        let receta = RecetaExportacion(nombre: "Datos", parametros: #"{"format":"jpeg","longEdge":300,"naming":"{creator} {title} {date:%Y}"}"#)
        await m.exportarLote(m.fotos.filter { [a, b].contains($0.id) }, receta: receta, a: salida)
        let hay = ((try? FileManager.default.contentsOfDirectory(atPath: salida.path)) ?? []).sorted()
        exige(hay.contains("Ana Ñíguez Playa al alba 1987.jpg") && hay.count == 2, "datos: salen \(hay); \(m.aviso ?? "")")
        let t = (try? SesionMotor(ruta: salida.appendingPathComponent("Ana Ñíguez Playa al alba 1987.jpg").path))?.leida
        exige(t?.camara == "Olympus OM-1" && t?.fecha == "1987-06" && t?.autor == "Ana Ñíguez", "datos: el fichero dice \(String(describing: t?.filas))")
        exige(urls.allSatisfy { u in
            m.fotos.first { $0.path == u.path }.flatMap { try? m.biblioteca?.comprobar(foto: $0.id) } == .intacto
        }, "datos: un original ha cambiado")
        // Quitar y volver a poner una la devuelve con lo suyo.
        do {
            try m.biblioteca?.quitar(fotos: [a])
            exige(try m.biblioteca?.devolver(fotos: [a]).first?.escrito == suyo, "datos: quitada y puesta otra vez, los pierde")
        } catch { exige(false, "datos: quitar y poner: \(error)") }
        paso("datos_t018", ["pistas": pistas, "salen": hay])
    }
}

extension SesionMotor {
    fileprivate var leida: FichaToma? { try? toma() }
}
