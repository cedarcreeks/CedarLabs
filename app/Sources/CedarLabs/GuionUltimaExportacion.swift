import CedarKit
import Foundation

/// Repetir la última exportación (T025, 24-dic): una app que se abre otra vez la recuerda, la orden del menú deja los mismos
/// ficheros que la hoja, byte a byte, y sin su carpeta lo dice y no exporta.
extension Guion {
    func comoLaUltimaVez(_ m: Modelo, carpeta: URL, exportados: InformeLote?, archivo: String) async {
        guard let ruta = m.biblioteca?.ruta else { return exige(false, "sin biblioteca") }
        // R1 y R5: otra apertura de la misma biblioteca trae lo mismo.
        let deNuevo = Modelo(rutaBiblioteca: ruta)
        exige(deNuevo.exportacionRecordada != nil && deNuevo.exportacionRecordada == m.exportacionRecordada && deNuevo.aviso == nil,
              "al abrir otra vez: \(String(describing: deNuevo.exportacionRecordada))")

        // R2: por el menú, con los campos que se cambiaron sin guardar (el lado largo a 150); si ya existe, se numera.
        let orden = m.tituloComoLaUltimaVez
        exige(orden == "Exportar como la última vez («Guion X6 bis» con cambios, a «\(carpeta.lastPathComponent)»)", orden)
        let hechos = (exportados?.entradas ?? []).compactMap { e -> String? in if case let .exportada(r) = e.resultado { r.path } else { nil } }
        let datos = { (rutas: [String]) in rutas.map { (try? Data(contentsOf: URL(fileURLWithPath: $0))) ?? Data() } }
        let antes = datos(hechos)
        _ = await esperar(tope: 5) { self.ventanaApp?.attachedSheet == nil && self.activaEnMenus([archivo, orden]) == true }
        m.ultimoLote = nil
        let porMenu = elegirEnMenus([archivo, orden])
        _ = await esperar(tope: 20) { m.ultimoLote != nil && m.lote == nil }
        let otros = (m.ultimoLote?.entradas ?? []).compactMap { e -> String? in if case let .exportada(r) = e.resultado { r.path } else { nil } }
        let iguales = zip(antes, datos(otros)).filter { !$0.isEmpty && $0 == $1 }.count
        exige(porMenu && otros.count == 3 && Set(otros).isDisjoint(with: hechos) && iguales == 3 && datos(hechos) == antes,
              "repetir por el menú (\(porMenu)): \(otros.map { ($0 as NSString).lastPathComponent }), \(iguales) iguales a los de la hoja")

        // R3: sin la carpeta, se dice y no se crea.
        let aparte = carpeta.deletingLastPathComponent().appendingPathComponent("x6_aparte")
        try? FileManager.default.removeItem(at: aparte)
        try? FileManager.default.moveItem(at: carpeta, to: aparte)
        m.ultimoLote = nil
        await m.exportarComoLaUltimaVez()
        exige(m.aviso?.contains("no está") == true && m.ultimoLote == nil && !FileManager.default.fileExists(atPath: carpeta.path),
              "sin la carpeta: aviso \(m.aviso ?? "ninguno")")
        await cerrarAviso(m)
        try? FileManager.default.moveItem(at: aparte, to: carpeta)
        paso("como_la_ultima_vez_t025", ["orden": orden, "por_menu": porMenu, "ficheros_iguales": iguales])
    }
}
