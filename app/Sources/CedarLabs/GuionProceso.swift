import AppKit
import CedarKit

/// Una foto revelada con el proceso anterior (T094): se queda en él hasta que se actualiza o se restablece, y las dos cosas se deshacen.
extension Guion {
    func procesoT094(_ m: Modelo) async {
        await conCopias(m, [("proceso.jpg", "srgb_q90.jpg")]) { _ in await proceso(m) }
    }

    private func proceso(_ m: Modelo) async {
        guard let f = m.fotos.first(where: { $0.nombre == "proceso.jpg" }) else { return exige(false, "proceso: no se importa la foto") }
        if m.seleccion != f.id { await m.seleccionar(f.id) }
        m.espacio = .darkroom
        if m.revelado == nil { m.pasarARevelado02() }
        func quieta() async -> Bool { await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento } != nil }
        guard await quieta(), let nueva = try? m.revelado?.fijando("light.exposure", 1) else { return exige(false, "proceso: la foto no se abre") }
        exige(!m.procesoDeAntes, "proceso: una foto nueva nace con el proceso de antes")
        // Como la guardó la beta 3: el mismo documento con el proceso 19.
        let texto = nueva.texto.replacingOccurrences(of: #""process":\s*[0-9]+"#, with: #""process":19"#, options: .regularExpression)
        guard texto != nueva.texto, let vieja = try? DocumentoRevelado(json: texto) else { return exige(false, "proceso: el documento no lleva proceso") }
        m.confirmar(.proceso2(vieja), desde: m.documento, nombre: "proceso: la de antes")
        guard await quieta() else { return exige(false, "proceso: la de antes no se revela") }
        let deAntes = bytes(m.editada)
        exige(m.procesoDeAntes, "proceso: no se dice que la foto es de antes")
        await capturar("94_proceso_de_antes")

        // Mover un control no la cambia de proceso.
        if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.contrast" }) {
            await finDeEvento("proceso, antes del contraste")
            let partida = m.documento
            m.previsualizar(c, enseñado: 10)
            m.confirmar(c, desde: partida)
            await finDeEvento("proceso, contraste")
            exige(m.procesoDeAntes, "proceso: mover el contraste la pasa al nuevo")
            m.undoManager?.undo()
            exige(await esperar(tope: 5) { m.documento == .proceso2(vieja) } != nil, "proceso: el contraste no se deshace")
        }
        await finDeEvento("proceso, antes de actualizar")
        m.actualizarProceso()
        exige(!m.procesoDeAntes && m.revelado == nueva, "proceso: actualizar no deja los mismos ajustes con el proceso nuevo")
        exige(await quieta() && bytes(m.editada) != deAntes, "proceso: con +1 de exposición, actualizar no cambia la foto")
        exige(await esperar(tope: 5) { (try? m.biblioteca?.documento(foto: f.id)) == .proceso2(nueva) } != nil, "proceso: la actualizada no se guarda")
        await capturar("94_proceso_actualizada")
        await finDeEvento("proceso, actualizada")
        m.undoManager?.undo()
        exige(await esperar(tope: 5) { m.documento == .proceso2(vieja) } != nil && m.procesoDeAntes, "proceso: actualizar no se deshace")
        exige(await quieta() && bytes(m.editada) == deAntes, "proceso: al deshacer, la foto no sale como antes")
        await finDeEvento("proceso, deshecha")
        m.restablecer()
        exige(!m.procesoDeAntes, "proceso: restablecer la deja en el de antes")
        await finDeEvento("proceso, restablecida")
        paso("proceso_t094", [:])
    }
}
