import AppKit
import CedarKit

/// B4: cada deslizador del revelado enseña lo que dice el documento. Con una celda observable por control (para que mover
/// uno no vuelva a evaluar los demás, T036), una celda sin poner al día dejaría el deslizador en un valor viejo, por
/// ejemplo tras deshacer. Se compara cada celda con el documento leído control a control por la frontera. Mirarlo en la
/// vista no se pudo (21-dic): SwiftUI deja en el `NSSlider` el valor normalizado y sin nombre, su árbol de accesibilidad
/// no enseña los deslizadores a la propia app, y la lista recicla filas fuera de la vista sin volver a evaluarlas.
extension Guion {
    /// Las celdas del inspector con el documento: al menos 5, y ninguna distinta.
    @discardableResult
    func celdasSiguenAlDocumento(_ m: Modelo, _ cuando: String) -> Bool {
        let d = m.celdasDesalineadas()
        let ok = d.celdas >= 5 && d.distintas.isEmpty
        exige(ok, "\(cuando): \(d.celdas) celdas (al menos 5); distintas del documento: \(d.distintas.prefix(4))")
        return ok
    }

    /// Tres controles con celda: mover, soltar, deshacer y rehacer, y en cada paso las celdas con el documento.
    func deslizadoresB4(_ m: Modelo) async {
        _ = await esperar { m.editada != nil && m.revelado != nil }
        var resultados: [String: Bool] = ["al_empezar": celdasSiguenAlDocumento(m, "B4 al empezar")]
        let elegidos = m.secciones.flatMap(\.controles)
            .filter { m.tieneCelda($0.id) && m.activo($0) && $0.max > $0.defecto }
            .prefix(3)
        exige(elegidos.count == 3, "B4: \(elegidos.count) controles con celda (hacen falta 3)")
        for c in elegidos {
            let antes = m.documento
            m.previsualizar(c, enseñado: c.cuantizar(c.defecto + (c.max - c.defecto) * 0.4))
            resultados["\(c.id)_arrastrar"] = celdasSiguenAlDocumento(m, "B4 al arrastrar \(c.nombre)")
            m.confirmar(c, desde: antes)
            await finDeEvento("B4 \(c.nombre)")
            resultados["\(c.id)_soltar"] = celdasSiguenAlDocumento(m, "B4 tras soltar \(c.nombre)")
            m.undoManager?.undo()
            exige(m.documento == antes, "B4: deshacer \(c.nombre) no devolvió el documento")
            resultados["\(c.id)_deshacer"] = celdasSiguenAlDocumento(m, "B4 tras deshacer \(c.nombre)")
            m.undoManager?.redo()
            resultados["\(c.id)_rehacer"] = celdasSiguenAlDocumento(m, "B4 tras rehacer \(c.nombre)")
            m.undoManager?.undo()
        }
        paso("deslizadores_b4", resultados.mapValues { $0 as Any }.merging(["controles": elegidos.map(\.id)]) { a, _ in a })
    }
}
