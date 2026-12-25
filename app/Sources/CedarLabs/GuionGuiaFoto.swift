import AppKit
import CedarKit

/// La guía de composición sobre la foto (T095, DT140), por la app: el menú «Vista», dónde se dibuja y cuándo se quita.
extension Guion {
    func guiaSobreLaFotoT095(_ m: Modelo, _ urls: [URL]) async {
        guard let u = urls.first, let f = m.fotos.first(where: { $0.nombre == u.lastPathComponent }) else { return exige(false, "guía: no entra la foto") }
        let (espacio, guia, orientacion) = (m.espacio, m.guiaRecorte, m.orientacionGuia)
        defer { (m.espacio, m.guiaRecorte, m.orientacionGuia, m.guiaEnLaFoto) = (espacio, guia, orientacion, false) }
        m.espacio = .darkroom
        await m.seleccionar(f.id)
        m.zoom(.ajustar)
        exige(await esperar(tope: 8) { m.seleccion == f.id && m.editada != nil && m.revelado != nil && (self.lienzo()?.bounds.width ?? 0) > 1 } != nil, "guía: la foto no se abre")
        await finDeEvento("guía, abierta")
        exige(!m.guiaEnLaFoto && lienzo()?.guia == nil, "guía: puesta sin pedirla")
        /// Lo dibujado encima en (`x`, `y`) de la foto, de 0 a 1.
        func tinta(_ x: Double, _ y: Double) -> CGFloat {
            guard let l = lienzo(), let e = l.subviews.first(where: { $0 is EncimaVisor }) else { return -1 }
            guard !e.isHidden else { return 0 }
            let z = CGRect(x: x * l.bounds.width - 1, y: y * l.bounds.height - 1, width: 2, height: 2)
            guard let rep = e.bitmapImageRepForCachingDisplay(in: z) else { return -1 }
            e.cacheDisplay(in: z, to: rep)
            return rep.colorAt(x: rep.pixelsWide / 2, y: rep.pixelsHigh / 2)?.alphaComponent ?? -1
        }
        func dibuja(_ si: [(Double, Double)], _ no: [(Double, Double)], _ que: String) async {
            exige(await esperar(tope: 3) { si.allSatisfy { tinta($0.0, $0.1) > 0.3 } && no.allSatisfy { tinta($0.0, $0.1) == 0 } } != nil,
                  "guía, \(que): en las líneas \(si.map { tinta($0.0, $0.1) }), y fuera \(no.map { tinta($0.0, $0.1) })")
        }
        let tercios = [(1.0 / 3, 0.5), (2.0 / 3, 0.2), (0.1, 1.0 / 3), (0.9, 2.0 / 3)], libre = [(0.5, 0.5), (0.1, 0.1), (0.8, 0.5)]
        let documento = m.documento
        // El menú es del sistema y se llama como diga él.
        let vista = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Navegador" } == true }?.title ?? "-"
        guard let nombre = Modelo.guias.first(where: { $0.id == "thirds" })?.nombre, let ninguna = Modelo.guias.first(where: { $0.id == "none" })?.nombre else { return exige(false, "guía: sin lista") }
        exige(elegirEnMenus([vista, "Guía sobre la foto", nombre]), "guía: no está en el menú")
        exige(await esperar(tope: 3) { m.guiaEnLaFoto && self.lienzo()?.guia?.guia.id == "thirds" } != nil, "guía: el menú no la pone")
        await dibuja(tercios, libre, "tercios")
        await capturar("79d_guia_tercios")
        exige(UserDefaults.standard.bool(forKey: Modelo.claveGuiaFoto), "guía: no se guarda")
        // Recortando la lleva el recorte; y con el antes y el después, ninguna.
        m.herramientaRecorte = true
        exige(await esperar(tope: 4) { self.lienzo()?.recorte != nil && self.lienzo()?.guia == nil } != nil, "guía: sigue con la herramienta de recorte")
        m.herramientaRecorte = false
        exige(await esperar(tope: 4) { self.lienzo()?.recorte == nil && self.lienzo()?.guia != nil } != nil, "guía: no vuelve al cerrar el recorte")
        m.comparar = true
        exige(await esperar(tope: 4) { self.lienzo()?.guia == nil } != nil, "guía: sigue con el antes y el después")
        m.comparar = false
        // Otra: el centro, que en los tercios está libre.
        m.elegirGuia("diagonal")
        exige(await esperar(tope: 3) { self.lienzo()?.guia?.guia.id == "diagonal" } != nil, "guía: no cambia a la diagonal")
        await capturar("79e_guia_diagonal")
        exige(elegirEnMenus([vista, "Guía sobre la foto", ninguna]), "guía: no se puede quitar en el menú")
        exige(await esperar(tope: 3) { !m.guiaEnLaFoto && self.lienzo()?.guia == nil } != nil, "guía: el menú no la quita")
        await dibuja([], tercios + libre, "quitada")
        exige(m.guiaRecorte == "diagonal" && m.documento == documento, "guía: al quitarla cambia la del recorte (\(m.guiaRecorte)) o la foto")
        paso("guia_t095", [:])
    }
}
