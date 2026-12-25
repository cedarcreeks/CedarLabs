import AppKit
import CedarKit

/// Una proporción de recorte propia (T099), por su menú y su hoja: se escribe, se dice lo que no vale, se queda en el menú y en las
/// preferencias, se vuelve a elegir y se quita.
extension Guion {
    func proporcionPropiaT099(_ m: Modelo) async {
        let tenia = m.proporcionesPropias, recordada = m.proporcionRecordada
        m.proporcionesPropias = ProporcionesPropias()
        await conCopias(m, [("a_medida.jpg", "srgb_q90.jpg")]) { _ in await proporcionPropia(m) }
        m.proporcionesPropias = tenia
        m.proporcionRecordada = recordada
    }

    private func proporcionPropia(_ m: Modelo) async {
        guard let f = m.fotos.first(where: { $0.nombre == "a_medida.jpg" }) else { return exige(false, "proporción propia: no está la copia") }
        if m.seleccion != f.id { await m.seleccionar(f.id) }
        m.espacio = .darkroom
        if m.revelado == nil { m.pasarARevelado02() }
        exige(await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.vistaRecorte != nil } != nil, "proporción propia: no se abre")
        func menu() -> NSPopUpButton? { controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title.hasPrefix("Proporción: ") } }
        func elige(_ titulo: String) async -> Bool {
            _ = await asentado { menu() }
            guard let b = menu() else { return false }
            let ok = ElectorMenu(b, titulo).abrirYElegir()
            await finDeEvento("T099, \(titulo)")
            return ok
        }
        func hoja(abierta: Bool) async -> Bool { await esperar(tope: 5) { (m.hojaProporcion != nil) == abierta && (self.ventanaApp?.attachedSheet != nil) == abierta } != nil }
        func cabe(_ x: Double, _ y: Double) -> Bool {
            guard let i = m.info, let r = m.vistaRecorte?.rect, r.count == 4 else { return false }
            let a = (r[2] - r[0]) * Double(i.width), b = (r[3] - r[1]) * Double(i.height)
            return abs(a / b / (x / y) - 1) < 0.001 && max(a / Double(i.width), b / Double(i.height)) > 0.999
        }

        let antes = m.documento
        let pedida = await elige("Otra proporción…"), abierta = await hoja(abierta: true), campos = camposHoja()
        exige(pedida && abierta && campos.count == 3, "proporción propia: elegida \(pedida), hoja \(abierta), campos \(campos.count)")
        guard campos.count == 3 else { return }
        exige(campos.map(\.stringValue) == ["3", "2", ""], "proporción propia: la hoja empieza en \(campos.map(\.stringValue))")
        // Lo que no vale se dice, y ni cambia la foto ni cierra la hoja.
        _ = teclear(campos[1], "0")
        _ = pulsar("Aplicar", en: ventanaApp?.attachedSheet) { m.aplicarHojaProporcion() }
        await finDeEvento("T099, un cero")
        exige(m.hojaProporcion?.error?.contains("números positivos") == true && m.documento == antes, "proporción propia: de un cero dice «\(m.hojaProporcion?.error ?? "nada")»")
        await capturar("99_proporcion_no_vale")
        for (c, s) in zip(camposHoja(), ["9", "16", "Historia"]) { _ = teclear(c, s) }
        _ = pulsar("Aplicar", en: ventanaApp?.attachedSheet) { m.aplicarHojaProporcion() }
        let cerrada = await hoja(abierta: false)
        exige(cerrada && cabe(9, 16), "proporción propia: hoja cerrada \(cerrada), recorte \(Guion.describir(m.vistaRecorte)); «\(m.hojaProporcion?.error ?? "-")»")
        exige(await esperar(tope: 3) { menu()?.title == "Proporción: Historia" } != nil, "proporción propia: el menú dice «\(menu()?.title ?? "-")»")
        // Como al volver a abrir la app.
        exige(Modelo.proporcionesGuardadas().todas == [.init(nombre: "Historia", ancho: 9, alto: 16)], "proporción propia: en las preferencias hay \(Modelo.proporcionesGuardadas().todas)")
        await capturar("99_proporcion_propia")

        let cuadrada = await elige("1 × 1"), esCuadrada = cabe(1, 1)
        let otraVez = await elige("Historia")
        exige(cuadrada && esCuadrada && otraVez && cabe(9, 16), "proporción propia: volver a ella desde el menú: \(cuadrada) \(esCuadrada) \(otraVez) \(Guion.describir(m.vistaRecorte))")
        for _ in 0..<3 { undo?.undo(); await finDeEvento("T099, deshacer") }
        exige(m.documento == antes, "proporción propia: tres deshacer no dejan la foto como estaba")

        m.proporcionesPropias.quitar("Historia")
        await finDeEvento("T099, quitada")
        exige(Modelo.proporcionesGuardadas().todas.isEmpty, "proporción propia: quitada, sigue en las preferencias")
        let sigue = await elige("Historia")
        exige(!sigue && m.documento == antes, "proporción propia: quitada, sigue en el menú")
        paso("proporcion_propia_t099", [:])
    }
}
