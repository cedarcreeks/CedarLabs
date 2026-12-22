import AppKit
import CedarKit
import Foundation

/// T037 (I13.6, §18.2, «priorizar las interacciones del usuario»): un deslizador mientras corre un lote de exportación. Seis
/// deslizadores esenciales, 10 pasos cada uno sobre la foto de 12 MP, sin lote y con un lote de 48 exportaciones de esa foto
/// a tamaño completo en marcha. Entra observando: apunta la latencia frente al umbral de A8, no la exige; sí exige que el
/// lote acabe con todas escritas y que el documento vuelva al de partida.
extension Guion {
    static let controlesT037 = ["light.exposure", "light.contrast", "light.shadows", "color.saturation", "wb.temp", "effects.clarity"]

    /// Los seis arrastres; por control, las latencias y cuántos pasos acabaron con el lote aún en marcha.
    private func arrastresT037(_ m: Modelo, _ base: Documento) async -> [(id: String, lat: [Double], conLote: Int, motor: [Double], despues: [Double])] {
        let todos = m.secciones.flatMap(\.controles)
        var out: [(id: String, lat: [Double], conLote: Int, motor: [Double], despues: [Double])] = []
        for id in Guion.controlesT037 {
            guard let c = todos.first(where: { $0.id == id }) else {
                exige(false, "T037: falta el control \(id)")
                continue
            }
            let hasta = c.max != c.defecto ? c.max : c.min
            var lat: [Double] = [], conLote = 0, motor: [Double] = [], despues: [Double] = []
            for i in 1...10 {
                let antes = m.editada
                m.previsualizar(c, enseñado: c.defecto + (hasta - c.defecto) * 0.5 * Double(i) / 10)
                guard await esperar(tope: 3, { m.editada !== antes }) != nil, let l = m.ultimaLatencia else { break }
                lat.append(l)
                motor.append(m.ultimoMotor ?? -1)
                despues.append(m.ultimaEspera?.despues ?? -1)
                if m.lote != nil { conLote += 1 }
            }
            m.acabarArrastre()
            let antes = m.editada
            m.previsualizar(base)
            _ = await esperar(tope: 3) { m.editada !== antes }
            out.append((id: id, lat: lat, conLote: conLote, motor: motor, despues: despues))
        }
        return out
    }

    func fluidezConLoteT037(_ m: Modelo) async {
        guard let url = grande, let g = m.fotos.first(where: { $0.nombre == url.lastPathComponent }), m.seleccion == g.id,
              m.revelado != nil
        else {
            exige(false, "T037: hace falta la foto de 12 MP activa y en 0.2 (tras A8)")
            return
        }
        let t0 = Date()
        let marcoPrevio = await aPantallaCompleta(m)
        let geometria = geometriaVisor()
        let base = m.documento
        let sin = await arrastresT037(m, base)
        let carpeta = dir.appendingPathComponent("t037_lote")
        try? FileManager.default.removeItem(at: carpeta)
        let receta = RecetaExportacion(nombre: "Guion T037", parametros: #"{"format":"jpeg","quality":90}"#)
        m.ultimoLote = nil
        let tl = Date()
        let tarea = Task { await m.exportarLote(Array(repeating: g, count: 48), receta: receta, a: carpeta) }
        let empezo = await esperar(tope: 5) { m.lote != nil } != nil
        let latido = Latido()
        latido.empezar()
        let con = await arrastresT037(m, base)
        latido.parar()
        let loteSeguia = m.lote != nil
        await tarea.value
        let segundosLote = Date().timeIntervalSince(tl)
        let exportadas = (m.ultimoLote?.entradas ?? []).filter { e in
            if case .exportada = e.resultado { return true }
            return false
        }.count
        exige(empezo && exportadas == 48, "T037: el lote no acabó con las 48 escritas: empezó \(empezo), \(exportadas) (aviso \(m.aviso ?? "-"))")
        exige(m.documento == base, "T037: el documento no volvió al de partida")
        if m.aviso != nil { await cerrarAviso(m) }
        try? FileManager.default.removeItem(at: carpeta)

        let cifras = { (v: [Double]) -> (p50: Double, p95: Double) in
            let s = v.sorted()
            guard !s.isEmpty else { return (-1, -1) }
            return ((s[s.count / 2] * 10_000).rounded() / 10, (s[min(s.count - 1, s.count * 95 / 100)] * 10_000).rounded() / 10)
        }
        var filas: [[String: Any]] = []
        var fuera: [String] = []
        for (a, b) in zip(sin, con) {
            let (s50, s95) = cifras(a.lat), (c50, c95) = cifras(b.lat)
            filas.append(["id": a.id, "sin_lote_p50_ms": s50, "sin_lote_p95_ms": s95, "con_lote_p50_ms": c50, "con_lote_p95_ms": c95,
                          "pasos": b.lat.count, "pasos_con_lote": b.conLote,
                          "con_lote_pasos_ms": b.lat.map { ($0 * 10_000).rounded() / 10 },
                          "con_lote_motor_pasos_ms": b.motor.map { ($0 * 10_000).rounded() / 10 },
                          "con_lote_espera_despues_pasos_ms": b.despues.map { ($0 * 10_000).rounded() / 10 }])
            if c95 > Guion.topeA8 * 1000 { fuera.append("\(a.id) \(Int(c95.rounded())) ms") }
        }
        if let marco = marcoPrevio { ventanaApp?.setFrame(marco, display: true) }
        paso("fluidez_con_lote_t037", ["segundos": Date().timeIntervalSince(t0), "cumple": fuera.isEmpty, "fuera": fuera,
                                       "geometria": geometria,
                                       "lote_segundos": (segundosLote * 10).rounded() / 10, "lote_seguia_al_acabar": loteSeguia,
                                       "hueco_max_hilo_principal_ms": (latido.maximo * 10_000).rounded() / 10,
                                       "por_deslizador": filas])
    }
}
