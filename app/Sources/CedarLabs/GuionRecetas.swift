import AppKit
import CedarKit

/// Poner al día una receta propia con la foto abierta y ordenarlas en carpetas (T026, DT143), por la hoja y los menús.
extension Guion {
    func recetasT026(_ m: Modelo, _ urls: [URL]) async {
        let fotos = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent } }
        guard fotos.count == 2, let b = m.biblioteca else { return exige(false, "recetas: entran \(fotos.count) fotos") }
        let espacio = m.espacio, deAntes = Set(m.recetasRevelado.map(\.id))
        defer {
            m.hojaRecetas = nil
            for r in m.recetasRevelado where !deAntes.contains(r.id) { try? b.borrarRecetaRevelado(r.id) }
            m.recargarRecetasRevelado()
            m.espacio = espacio
        }
        func abrir(_ f: Foto) async {
            m.espacio = .darkroom
            await m.seleccionar(f.id)
            exige(await esperar(tope: 8) { m.seleccion == f.id && m.editada != nil && m.revelado != nil } != nil, "recetas: \(f.nombre) no se abre")
        }
        func poner(_ v: [String: Double]) async {
            guard var d = m.revelado else { return exige(false, "recetas: sin revelado") }
            for (id, x) in v { d = (try? d.fijando(id, x)) ?? d }
            m.confirmar(.proceso2(d), desde: m.documento, nombre: "Ajustes")
            await finDeEvento("recetas, ajustes")
        }
        func guardada(_ id: Int64) -> DocumentoRevelado? {
            if case let .proceso2(d)? = try? b.documentoDeReceta(id) { d } else { nil }
        }
        /// Un botón de la hoja: por AppKit, o por el modelo si no se deja.
        func boton(_ t: String, _ porElModelo: () -> Void) async {
            _ = pulsar(t, en: ventanaApp?.attachedSheet, si: porElModelo)
            await finDeEvento("recetas, \(t)")
        }
        let edicion = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Recetas de revelado…" } == true }?.title ?? "-"

        // Una receta de luz, y la foto sigue cambiando.
        await abrir(fotos[0])
        await poner(["light.exposure": 0.4])
        guard let r = m.revelado.flatMap({ try? b.crearRecetaRevelado("Suave", documento: $0, grupos: ["light"]) }) else { return exige(false, "recetas: no se guarda") }
        // Otra, de un negativo: con esta foto, que no lo es, su conversión tiene que quedarse.
        let negativo = m.revelado.flatMap { try? $0.conMaterial("negative_bw") }
        let deNegativo = negativo.flatMap { try? b.crearRecetaRevelado("De negativo", documento: $0, grupos: ["light", "convertNegative"]) }
        m.recargarRecetasRevelado()
        let vieja = guardada(r.id)
        await poner(["light.exposure": 1.1, "light.contrast": -20, "color.saturation": 30])
        let (foto1, foto2) = (try? b.documento(foto: fotos[0].id), try? b.documento(foto: fotos[1].id))

        exige(elegirEnMenus([edicion, "Recetas de revelado…"]), "recetas: el menú no abre la hoja")
        exige(await esperar(tope: 5) { m.hojaRecetas != nil && self.ventanaApp?.attachedSheet != nil } != nil, "recetas: no sale la hoja")
        m.elegirRecetaRevelado(r.id)
        await boton("Poner al día con esta foto") { m.ponerAlDiaReceta() }
        let nueva = guardada(r.id)
        exige((try? nueva?.valor("light.exposure")) == 1.1 && (try? nueva?.valor("light.contrast")) == -20, "recetas: al ponerla al día no guarda la luz de la foto")
        exige(m.hojaRecetas?.dicho?.contains("recetas1.jpg") == true, "recetas: dice «\(m.hojaRecetas?.dicho ?? "-")»")
        await boton("Deshacer") { m.volverALaRecetaDeAntes() }
        exige(vieja != nil && guardada(r.id) == vieja && m.hojaRecetas?.anterior == nil, "recetas: deshacer no la deja como estaba")
        await boton("Poner al día con esta foto") { m.ponerAlDiaReceta() }
        exige(guardada(r.id) == nueva, "recetas: la segunda vez no es lo mismo")

        m.elegirRecetaRevelado(deNegativo?.id)
        await boton("Poner al día con esta foto") { m.ponerAlDiaReceta() }
        let mixta = deNegativo.flatMap { guardada($0.id) }
        exige(mixta?.material == "negative_bw" && (try? mixta?.valor("light.exposure")) == 1.1, "recetas: la de un negativo no guarda su conversión, o no toma la luz")
        exige(m.hojaRecetas?.dicho?.contains("se queda como estaba") == true, "recetas: con otro material dice «\(m.hojaRecetas?.dicho ?? "-")»")
        m.elegirRecetaRevelado(r.id)
        exige(m.hojaRecetas?.anterior == nil && m.hojaRecetas?.dicho == nil, "recetas: al elegir otra sigue lo de la primera")

        // La carpeta, escrita; el nombre se queda.
        let campos = camposHoja()
        exige(campos.count == 2, "recetas: la hoja tiene \(campos.count) campos")
        if campos.count == 2 { exige(teclear(campos[1], "Playa"), "recetas: no se escribe la carpeta") }
        await finDeEvento("recetas, carpeta")
        await boton("Guardar") { m.guardarHojaReceta() }
        let puesta = m.recetasRevelado.first { $0.id == r.id }
        exige(puesta?.carpeta == "Playa" && puesta?.nombre == "Suave" && guardada(r.id) == nueva, "recetas: tras guardar, \(String(describing: puesta))")
        await capturar("81_recetas_hoja")
        await boton("Cerrar") { m.hojaRecetas = nil }
        exige(await esperar(tope: 4) { m.hojaRecetas == nil && self.ventanaApp?.attachedSheet == nil } != nil, "recetas: la hoja no se cierra")
        exige((try? b.documento(foto: fotos[0].id)) == foto1 && (try? b.documento(foto: fotos[1].id)) == foto2, "recetas: poner al día cambió una foto")

        // En la otra foto, por el menú: su carpeta, y la luz de la primera sin su color.
        await abrir(fotos[1])
        let menu = [edicion, m.tituloAplicarReceta], titulos = titulosEnMenus(menu)
        exige(titulos.firstIndex(of: "Playa").map { titulos.dropFirst($0 + 1).first == "Suave" } == true, "recetas: el menú es \(titulos)")
        exige(elegirEnMenus(menu + ["Suave"]), "recetas: el menú no la aplica")
        await finDeEvento("recetas, aplicada")
        exige(["light.exposure": 1.1, "light.contrast": -20, "color.saturation": 0].allSatisfy { (try? m.revelado?.valor($0.key)) == $0.value }, "recetas: aplicada, no es la de la foto")
        paso("recetas_t026", ["menu": titulos.count])
    }
}
