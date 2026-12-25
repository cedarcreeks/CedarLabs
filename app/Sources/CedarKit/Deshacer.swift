import Foundation

/// A quién apuntan los pasos de deshacer de una foto abierta. Cada vez que se abre una es otro, y los de la de antes dejan de valer en el
/// acto (T090, DT125).
public final class DestinoPasos: NSObject, Sendable {}

/// Lo que se hace cuando AppKit ya ha cerrado el grupo del suceso: el bucle principal lo llama justo después, en la misma vuelta.
@MainActor private final class TrasElSuceso: NSObject {
    let hacer: () -> Void
    init(_ h: @escaping () -> Void) { hacer = h }
    @objc func ya() { hacer() }
}

extension UndoManager {
    /// Olvida los pasos de `destino` sin tocar los demás. Con un grupo abierto, `removeAllActions(withTarget:)` deja en la pila un paso vacío
    /// que a veces no se gasta nunca: «Deshacer» sigue encendido y no hace nada (25-dic, macOS 27.3: de 30.000 secuencias al azar, 450). Por
    /// eso espera a que el suceso acabe y el grupo se cierre. Cerrarlo a mano tumba la app cuando AppKit va a cerrarlo; y volver a encolarse
    /// hasta verlo cerrado la cuelga, porque el bucle no llega a donde se cierra. Los modos son los del gestor: con el ratón apretado o una
    /// hoja delante no cierra nada, y adelantarse ahí deja el mismo paso vacío.
    @MainActor public func olvidar(_ destino: DestinoPasos) {
        guard groupingLevel > 0 else { return removeAllActions(withTarget: destino) }
        // El encargo retiene el destino, que el gestor no retiene; y el bucle retiene el encargo.
        let encargo = TrasElSuceso { [weak self] in self?.removeAllActions(withTarget: destino) }
        RunLoop.main.perform(#selector(TrasElSuceso.ya), target: encargo, argument: nil, order: NSUndoCloseGroupingRunLoopOrdering + 1,
                             modes: runLoopModes)
    }
}
