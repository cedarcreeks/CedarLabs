import AppKit
import CedarKit

/// T069, M2: las máscaras desde el inspector. El criterio, en `docs/PENDIENTES.md`: un ajuste mueve la foto sólo donde llega la
/// máscara (fuera, ni un bit) y se deshace en un paso.
extension Guion {
    func mascarasT069(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil && m.revelado != nil && !m.secciones.isEmpty }
        guard m.revelado != nil, let w = ventanaApp else { exige(false, "T069: sin ventana o sin revelado de 0.2"); return }
        var r: [String: Any] = [:]
        func anota(_ clave: String, _ bien: Bool, _ detalle: @autoclosure () -> String) {
            r[clave] = bien
            exige(bien, "T069, \(clave): \(detalle())")
        }
        /// Espera a que la vista cumpla algo: tras cada cambio puede llegar antes un borrador.
        func vista(_ que: (Data) -> Bool) async -> Bool { await esperar(tope: 8) { self.bytes(m.editada).map(que) ?? false } != nil }

        let (desplegadas, mas, partida) = (m.desplegadas, m.masDesplegadas, m.documento)
        var pasos = 0
        m.verAntes = false
        m.comparar = false
        m.herramientaRecorte = false
        m.elegirControl(nil)
        m.desplegadas = [Modelo.seccionMascaras]
        m.masDesplegadas = [Modelo.seccionMascaras]
        await finDeEvento("T069, sección abierta")
        try? await Task.sleep(for: .milliseconds(400))
        guard let img = m.editada, let limpia = bytes(img) else { exige(false, "T069: sin vista de partida"); return }
        let (alto, fila) = (img.height, img.bytesPerRow)
        func franja(_ d: Data, _ a: Double, _ b: Double) -> Data {
            d.subdata(in: Int(a * Double(alto)) * fila..<Int(b * Double(alto)) * fila)
        }
        /// Cuántas filas de una franja cambian respecto a la foto de partida, en tanto por uno.
        func cambia(_ d: Data, _ a: Double, _ b: Double) -> Double {
            let f = Int(a * Double(alto))..<Int(b * Double(alto))
            return Double(f.filter { d.subdata(in: $0 * fila..<($0 + 1) * fila) != limpia.subdata(in: $0 * fila..<($0 + 1) * fila) }.count) / Double(f.count)
        }

        // Añadir: una máscara, elegida, con sus deslizadores en la ventana; sin ajustes, la foto es la misma.
        m.anadirMascara("linear")
        await finDeEvento("T069, añadir")
        pasos += 1
        let conUna = m.documento
        anota("anadir", m.mascaras.map(\.nombre) == ["Lineal 1"] && m.mascara != nil, "\(m.mascaras), elegida \(String(describing: m.mascaraElegida))")
        let enVentana = await esperar(tope: 4) { self.controles().filter { $0 is NSSlider }.count == m.ajustablesVisibles.count }
        anota("deslizadores", enVentana != nil && m.controlesMascara.count == 18 && m.ajustablesVisibles.filter(m.esDeMascara).count == 18,
              "\(controles().filter { $0 is NSSlider }.count) en la ventana y \(m.ajustablesVisibles.count) en la lista")
        // Sin ajustes se ve en rojo dónde llega (M3); la foto, revelada aparte, es la misma.
        let roja = await vista { $0 != limpia } && m.mascaraEnRojo == m.mascaraElegida
        anota("sin_ajustes_igual", bytes(await m.revelarAparte(m.documento)) == limpia && roja, "roja \(roja), o la foto cambia con una máscara a cero")

        // Un arrastre: la foto cambia arriba y ni un bit por debajo de donde acaba el degradado (0,6). Un paso de deshacer. Y sólo se
        // vuelve a evaluar su deslizador.
        guard let c = m.controlesMascara.first(where: { $0.id == "mascara.exposure" }) else { exige(false, "T069: sin «Exposición»"); return }
        let (globalAntes, cuerpos, inspector) = (m.valorDocumento("light.exposure"), MedidaVistas.cuerposDeslizador, MedidaVistas.cuerposInspector)
        for i in 1...12 {
            m.previsualizar(c, enseñado: c.cuantizar(Double(i) / 8))
            try? await Task.sleep(for: .milliseconds(20))
        }
        let (deslizadores, inspectores) = (MedidaVistas.cuerposDeslizador - cuerpos, MedidaVistas.cuerposInspector - inspector)
        m.confirmar(c, desde: conUna)
        await finDeEvento("T069, exposición")
        pasos += 1
        r["cuerpos"] = ["deslizador": deslizadores, "inspector": inspectores]
        anota("solo_su_celda", deslizadores <= 14 && inspectores <= 1, "12 pasos evaluaron \(deslizadores) deslizadores y \(inspectores) inspectores")
        let soloArriba = await vista { cambia($0, 0.02, 0.4) > 0.99 && franja($0, 0.61, 1) == franja(limpia, 0.61, 1) }
        let d = bytes(m.editada) ?? Data()
        anota("solo_donde_llega", soloArriba, "cambia el \(Int(cambia(d, 0.02, 0.4) * 100)) % de las filas de dentro y el \(Int(cambia(d, 0.61, 1) * 100)) % de las de fuera")
        anota("la_de_toda_la_foto_no", m.valorDocumento("light.exposure") == globalAntes && m.valorDocumento(c.id) == 1.5,
              "toda la foto \(String(describing: m.valorDocumento("light.exposure"))), máscara \(String(describing: m.valorDocumento(c.id)))")
        await capturar("11_mascara_lineal")
        let conExposicion = m.documento
        anota("nombre_del_paso", undo?.undoActionName == "Lineal 1: Exposición", "«\(undo?.undoActionName ?? "-")»")
        undo?.undo()
        await finDeEvento("T069, deshacer")
        let deshecha = bytes(await m.revelarAparte(m.documento)) == limpia
        anota("un_paso", m.documento == conUna && deshecha && m.celda(c).valor == 0,
              "documento \(m.documento == conUna), imagen \(deshecha), celda \(m.celda(c).valor)")
        undo?.redo()
        await finDeEvento("T069, rehacer")
        anota("rehacer", m.documento == conExposicion && m.celda(c).valor == 1.5, "celda \(m.celda(c).valor)")

        // Con las flechas, como los demás.
        m.elegirControl(c.id)
        flecha(124, w)
        await finDeEvento("T069, flecha")
        pasos += 1
        anota("flecha", abs((m.valorDocumento(c.id) ?? 0) - 1.51) < 1e-9, "→ dejó \(String(describing: m.valorDocumento(c.id)))")

        // Ocultarla la quita de la foto sin borrarla; volver a verla, la devuelve.
        if let x = m.mascara {
            m.ordenMascara("mask.visible", ["id": x.id, "visible": false], nombre: "Ocultar")
            await finDeEvento("T069, ocultar")
            anota("ocultar", await vista { $0 == limpia }, "oculta, la foto no es la de partida")
            m.ordenMascara("mask.visible", ["id": x.id, "visible": true], nombre: "Ver")
            await finDeEvento("T069, ver")
            anota("ver", await vista { $0 != limpia }, "de vuelta, la foto sigue como la de partida")
            // La copia invertida llega adonde la otra no: con las dos, cambia toda la foto.
            m.duplicarMascara(x, invertida: true)
            await finDeEvento("T069, duplicar")
            pasos += 3
            anota("duplicar", m.mascaras.map(\.nombre) == ["Lineal 1", "Lineal 1, copia 1"] && m.mascaras.last?.invertida == true && m.mascara == m.mascaras.last,
                  "\(m.mascaras.map { "\($0.nombre) \($0.invertida)" }), elegida \(m.mascara?.nombre ?? "-")")
            anota("invertida_abajo", await vista { cambia($0, 0.61, 0.98) > 0.99 }, "la copia invertida no cambia la parte de abajo")
            // El nombre, por la hoja, sin cambiar cuál está elegida.
            let elegida = m.mascaraElegida
            m.hojaMascara = BorradorMascara(id: x.id, texto: "  Cielo ")
            let hoja = await esperar(tope: 4) { w.attachedSheet != nil } != nil
            m.guardarNombreMascara()
            await finDeEvento("T069, renombrar")
            let cerrada = await esperar(tope: 4) { w.attachedSheet == nil } != nil
            pasos += 1
            anota("renombrar", hoja && cerrada && m.mascaras.first?.nombre == "Cielo" && m.mascaraElegida == elegida, "hoja \(hoja)/\(cerrada), \(m.mascaras.map(\.nombre))")
            m.elegirControl("mascara.contrast", traer: true)
            try? await Task.sleep(for: .milliseconds(700))
            await capturar("11_mascaras_lista")
            m.elegirControl(nil)
            m.ordenMascara("mask.delete", ["id": x.id], nombre: "Eliminar")
            await finDeEvento("T069, eliminar")
            pasos += 1
            anota("eliminar_otra", m.mascaras.count == 1 && m.mascaraElegida == elegida, "\(m.mascaras.map(\.nombre)), elegida \(String(describing: m.mascaraElegida))")
        }

        // Otra foto no hereda la elegida, y al volver todo sigue guardado.
        let guardado = m.documento
        if let otra = m.fotos.first(where: { $0.id != digital.id }) {
            await m.seleccionar(otra.id)
            anota("otra_foto", m.mascaraElegida == nil && m.mascaras.isEmpty, "elegida \(String(describing: m.mascaraElegida)) en «\(otra.nombre)»")
            await m.seleccionar(digital.id)
            _ = await esperar { m.editada != nil }
            anota("guardado", m.documento == guardado && m.mascaraElegida == nil, "al volver, el documento no es el que se guardó")
        }
        // Cambiar de foto vacía el deshacer: se vuelve al de partida con un paso, y ése se deshace también.
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        await finDeEvento("T069, fin")
        anota("como_estaba", await vista { $0 == limpia } && m.mascaras.isEmpty, "la foto no quedó como estaba")
        (m.desplegadas, m.masDesplegadas) = (desplegadas, mas)
        r["pasos"] = pasos
        paso("mascaras_t069", r)
    }
}
