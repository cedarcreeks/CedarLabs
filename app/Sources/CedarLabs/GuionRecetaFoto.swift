import AppKit
import CedarKit

/// Con qué ajustes de cámara se hizo la foto y de qué receta son (T098), como se leen en el inspector: con los datos del fichero, y en el
/// apartado de recetas, con el botón que abre su ficha. Una foto sin ellos no dice nada.
extension Guion {
    func recetaDeLaFotoT098(_ m: Modelo) async {
        await conCopias(m, [("de_la_camara.jpg", "fuji_eggers.jpg"), ("sin_receta.jpg", "srgb_q90.jpg")]) { _ in await recetaDeLaFoto(m) }
    }

    private func recetaDeLaFoto(_ m: Modelo) async {
        func plano(_ s: String) -> String { s.lowercased().filter { !$0.isWhitespace }.replacingOccurrences(of: "−", with: "-").replacingOccurrences(of: "–", with: "-") }
        func abre(_ nombre: String) async -> Bool {
            guard let f = m.fotos.first(where: { $0.nombre == nombre }) else { return false }
            if m.seleccion != f.id { await m.seleccionar(f.id) }
            m.espacio = .darkroom
            if m.revelado == nil { m.pasarARevelado02() }
            return await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.toma != nil } != nil
        }
        func menuRecetas() -> NSPopUpButton? {
            controles().lazy.compactMap { $0 as? NSPopUpButton }.first { $0.title.hasPrefix("Elegir una receta") || $0.title.hasPrefix("Receta: ") }
        }
        /// Lo que se lee en el inspector con el apartado de recetas arriba, o con el final de la lista a la vista.
        func lee(alFinal: Bool) async -> (sv: NSScrollView, textos: [(texto: String, caja: NSRect)])? {
            _ = await asentado { menuRecetas() }
            guard let ancla = menuRecetas(), let sv = ancla.enclosingScrollView, let doc = sv.documentView else { return nil }
            for _ in 0..<(alFinal ? 3 : 1) {  // la lista crece al enseñar lo de abajo
                let y = alFinal ? doc.bounds.height : ancla.convert(ancla.bounds, to: doc).minY - 20
                sv.contentView.scroll(to: NSPoint(x: 0, y: max(0, min(y, doc.bounds.height - sv.contentView.bounds.height))))
                sv.reflectScrolledClipView(sv.contentView)
                try? await Task.sleep(for: .milliseconds(400))
            }
            return (sv, leido(sv).map { ($0.texto, $0.caja) })
        }
        guard await abre("de_la_camara.jpg"), let w = ventanaApp else { return exige(false, "receta de la foto: no se abre") }
        let documento = m.documento
        m.recetaCamara = nil
        await finDeEvento("T098, abierta")
        guard let r = await lee(alFinal: false) else { return exige(false, "receta de la foto: no hay apartado de recetas") }
        guard let boton = r.textos.first(where: { plano($0.texto).contains(plano("La de esta foto: Eggers")) }) else {
            return exige(false, "receta de la foto: no se ofrece su ficha: \(r.textos.map(\.texto))")
        }
        await capturar("98_la_de_esta_foto")
        try? await Task.sleep(for: .seconds(1))  // como en T050: recién leída, un clic de cada tres se perdía (T053)
        clic(r.sv.convert(NSPoint(x: boton.caja.midX, y: boton.caja.midY), to: nil), w)
        exige(await esperar(tope: 3) { m.recetaCamara?.id == "fuji.eggers" } != nil, "receta de la foto: su botón no abre la ficha")
        let conFicha = plano(await lee(alFinal: false)?.textos.map(\.texto).joined() ?? "")
        exige(conFicha.contains(plano("ya la trae puesta de la cámara")) && !conFicha.contains(plano("La de esta foto")), "receta de la foto: con la ficha se lee \(conFicha)")
        m.recetaCamara = nil
        await finDeEvento("T098, ficha cerrada")

        guard let f = await lee(alFinal: true) else { return exige(false, "receta de la foto: sin datos del fichero") }
        exige(plano(f.textos.map(\.texto).joined()).contains(plano("con claridad 0 en vez de +3")), "receta de la foto: en los datos no está: \(f.textos.map(\.texto))")
        guard let ajustes = f.textos.first(where: { plano($0.texto).contains(plano("Ajustes de la cámara")) }) else {
            return exige(false, "receta de la foto: no están sus ajustes: \(f.textos.map(\.texto))")
        }
        try? await Task.sleep(for: .seconds(1))
        clic(f.sv.convert(NSPoint(x: ajustes.caja.midX, y: ajustes.caja.midY), to: nil), w)
        await finDeEvento("T098, ajustes abiertos")
        let abiertos = plano(await lee(alFinal: true)?.textos.map(\.texto).joined(separator: "|") ?? "")
        exige(["FILM SIMULATION", "ACROS+G FILTER", "WB SHIFT", "R -5, B +5", "HIGH ISO NR"].allSatisfy { abiertos.contains(plano($0)) }, "receta de la foto: sus ajustes se leen «\(abiertos)»")
        await capturar("98_ajustes_de_la_camara")
        exige(m.documento == documento, "receta de la foto: mirarla cambió la foto")

        guard await abre("sin_receta.jpg") else { return exige(false, "receta de la foto: no se abre la otra") }
        await finDeEvento("T098, la otra")
        exige(m.toma?.receta == nil && m.toma?.ajustes_camara?.isEmpty == true, "receta de la foto: la otra dice \(String(describing: m.toma?.receta))")
        let otra = plano(await lee(alFinal: false)?.textos.map(\.texto).joined() ?? "")
        exige(!otra.contains(plano("La de esta foto")), "receta de la foto: se ofrece en una que no la tiene")
        paso("receta_de_la_foto_t098", ["ajustes": 12])
    }
}
