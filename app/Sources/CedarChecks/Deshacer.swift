import CedarKit
import Foundation

/// T090, DT125: olvidar los pasos de una foto al cambiar a otra, en cualquier momento del suceso, deja los de la biblioteca enteros y en su
/// orden, y ninguno que no haga nada.
@MainActor func comprobarDeshacer() {
    seccion("deshacer (T090): cambiar de foto en cualquier momento no deja pasos vacíos ni se lleva los de la biblioteca")
    final class Biblioteca: NSObject { var n = 0 }
    func suceso() { RunLoop.main.run(until: Date()) }
    // Con el ratón apretado, AppKit corre el bucle en otro modo, y ahí el grupo no se cierra. Necesita una fuente: sin ella acaba sin hacer nada.
    let arrastrando = RunLoop.Mode("NSEventTrackingRunLoopMode"), fuente = Port()
    RunLoop.main.add(fuente, forMode: arrastrando)
    defer { RunLoop.main.remove(fuente, forMode: arrastrando) }
    func marca(_ u: UndoManager, _ b: Biblioteca, _ v: Int) {
        let antes = b.n
        b.n = v
        u.registerUndo(withTarget: b) { x in MainActor.assumeIsolated { marca(u, x, antes) } }
        u.setActionName("Marca")
    }
    var g = SystemRandomNumberGenerator()
    /// Una tanda: con `olvida`, las secuencias en que algo queda mal, y la más corta.
    func tanda(_ casos: Int, _ olvida: (UndoManager, DestinoPasos) -> Void) -> (mal: Int, eterno: Int, ajenos: Int, corta: String) {
        var (mal, eterno, ajenos, corta) = (0, 0, 0, "")
        for _ in 0..<casos {
            let u = UndoManager(), b = Biblioteca()
            var foto = DestinoPasos(), hecho: [String] = [], valores = [0], abierto = false, deshechos = 0
            func ajuste(_ d: DestinoPasos) {
                u.registerUndo(withTarget: d) { x in MainActor.assumeIsolated { deshechos += 1; ajuste(x) } }
                u.setActionName("Exposición")
            }
            for _ in 0..<Int.random(in: 1...8, using: &g) {
                switch Int.random(in: 0..<8, using: &g) {
                case 6, 7: RunLoop.main.run(mode: arrastrando, before: Date()); hecho.append("~")
                case 0: ajuste(foto); hecho.append("ajuste")
                case 1:
                    marca(u, b, b.n + 1)
                    if abierto { valores[valores.count - 1] = b.n } else { valores.append(b.n) }
                    abierto = true
                    hecho.append("marca")
                case 2:
                    let vieja = foto
                    foto = DestinoPasos()
                    olvida(u, vieja)
                    hecho.append("otra foto")
                default: suceso(); hecho.append("|"); abierto = false
                }
            }
            suceso()
            olvida(u, foto)
            suceso()
            suceso()
            // Sólo quedan las marcas: un deshacer por suceso, cada uno al valor de antes.
            var visto = [b.n], k = 0
            while u.canUndo, k < 20 { u.undo(); suceso(); visto.append(b.n); k += 1 }
            while u.canRedo, k < 20 { u.redo(); suceso() }
            if k >= 20 { eterno += 1 }
            if deshechos > 0 { ajenos += 1 }
            if visto.reversed() != valores || b.n != valores.last {
                mal += 1
                if corta.isEmpty || hecho.joined().count < corta.count { corta = hecho.joined(separator: " ") }
            }
        }
        return (mal, eterno, ajenos, corta)
    }
    let bien = tanda(6_000) { $0.olvidar($1) }
    exige(bien.mal == 0 && bien.ajenos == 0, "\(bien.mal) de 6.000 secuencias quedan mal (\(bien.eterno) no se acaban, \(bien.ajenos) deshacen lo de otra foto); la más corta: \(bien.corta)")
    // La prueba, con lo que había antes: tiene que verlo.
    let antes = tanda(3_000) { $0.removeAllActions(withTarget: $1) }
    exige(antes.mal > 20 && antes.eterno > 5, "olvidar en el acto ya no deja pasos vacíos (\(antes.mal), \(antes.eterno) sin fin): macOS lo ha arreglado, o esto no lo ve")
    print("  6.000 secuencias; olvidando en el acto, \(antes.mal) de 3.000 quedan mal y \(antes.eterno) no se acaban nunca (\(antes.corta))")
}
