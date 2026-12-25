import CedarKit
import Foundation

/// Los ajustes de máscara guardados (T071, DT141): qué se guarda de una máscara, cuándo dice que son los suyos, y la biblioteca.
func comprobarAjustesMascara() {
    seccion("ajustes de máscara guardados (T071)")
    let d = FileManager.default.temporaryDirectory.appendingPathComponent("ajustes-\(getpid())")
    defer { try? FileManager.default.removeItem(at: d) }
    do {
        try FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        let b = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path)
        let j = { (o: [String: Any]) in String(decoding: try JSONSerialization.data(withJSONObject: o), as: UTF8.self) }
        // Un rango de color, con sus deslizadores, que son de la forma y no se guardan.
        var (r, id) = try DocumentoRevelado.neutro().enmascarando("mask.add", j(["kind": "luminanceRange"]), elegida: nil, ancho: 900, alto: 600)
        (r, id) = try r.enmascarando("mask.adjust", j(["values": ["exposure": -1.25, "color_sat": 20, "color_hue": 200]]), elegida: id, ancho: 900, alto: 600)
        guard let x = try r.mascaras().first else { return exige(false, "sin máscara") }
        let suyos = Mascara.paraGuardar(x.valores)
        exige(x.valores.keys.contains { $0.hasPrefix(Mascara.prefijoRango) } && suyos == ["exposure": -1.25, "color_sat": 20, "color_hue": 200], "se guardaría \(suyos)")
        exige(Mascara.paraGuardar([:]).isEmpty && Mascara.paraGuardar(["mascara.exposure": 0, "light.exposure": 1]).isEmpty, "guarda lo que no es")

        let g = try b.crearAjustesMascara("Cielo", suyos)
        exige(g.nombre == "Cielo" && g.ajustes == suyos && g.son(suyos), "\(g)")
        // Puestos en otra que ya tenía lo suyo, son ésos; y ésos, a la vuelta.
        var (s, otra) = try DocumentoRevelado.neutro().enmascarando("mask.add", j(["kind": "radial"]), elegida: nil, ancho: 900, alto: 600)
        (s, otra) = try s.enmascarando("mask.adjust", j(["values": ["contrast": 50, "exposure": 2]]), elegida: otra, ancho: 900, alto: 600)
        (s, otra) = try s.enmascarando("mask.applyEffect", j(["values": g.ajustes]), elegida: otra, ancho: 900, alto: 600)
        exige(try s.mascaras().first.map { Mascara.paraGuardar($0.valores) } == suyos, "puestos, no son los guardados")
        // Cuándo son los suyos: uno de más, uno de menos u otro valor, no; el tono de un tinte sin saturación no se ve.
        for (que, otros, si) in [("uno de más", suyos.merging(["hue": 1]) { $1 }, false), ("uno de menos", suyos.filter { $0.key != "exposure" }, false),
                                 ("otro valor", suyos.merging(["exposure": -1.24]) { $1 }, false), ("un cero", suyos.merging(["temp": 0]) { $1 }, true)] {
            exige(g.son(otros) == si, "\(que): \(!si)")
        }
        let sinTinte = try b.crearAjustesMascara("Sin tinte", ["exposure": 1, "color_hue": 90])
        exige(sinTinte.son(["exposure": 1]) && !g.son(suyos.merging(["color_hue": 10]) { $1 }), "el tono de un tinte cuenta al revés")
        // Lo que se rechaza, con su porqué; y nada de eso cambia la lista.
        func falla(_ que: String, _ dice: String, _ f: () throws -> Void) {
            do { try f(); exige(false, "\(que): no falla") } catch { exige("\(error)".contains(dice), "\(que): \(error)") }
        }
        let lista = try b.ajustesMascara()
        falla("repetido", "«Cielo»") { _ = try b.crearAjustesMascara("Cielo", ["exposure": 1]) }
        falla("vacío", "nombre") { _ = try b.crearAjustesMascara(" ", ["exposure": 1]) }
        falla("a cero", "a cero") { _ = try b.cambiarAjustesMascara(g.id, [:]) }
        falla("ninguno", "99") { try b.borrarAjustesMascara(99) }
        exige(try b.ajustesMascara() == lista && lista.map(\.nombre) == ["Cielo", "Sin tinte"], "la lista queda \(lista.map(\.nombre))")
        exige(try b.cambiarAjustesMascara(g.id, ["temp": 5]).ajustes == ["temp": 5] && b.renombrarAjustesMascara(g.id, a: "Nubes").nombre == "Nubes", "cambiar o renombrar")
        try b.borrarAjustesMascara(sinTinte.id)
        let otraVez = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path).ajustesMascara()
        exige(otraVez.map(\.nombre) == ["Nubes"] && otraVez.first?.ajustes == ["temp": 5], "al volver a abrir: \(otraVez)")
    } catch { exige(false, "\(error)") }
}

/// Los de Lightroom y Camera Raw (T071, DT144): el fichero manda dónde van, no se repiten, no se pisan y no se callan.
func comprobarAjustesDeLightroom() {
    seccion("ajustes de máscara de Lightroom y Camera Raw (T071)")
    let fm = FileManager.default, d = fm.temporaryDirectory.appendingPathComponent("ajustes-lr-\(getpid())")
    defer { try? fm.removeItem(at: d) }
    func lua(_ titulo: String, _ valores: String) -> Data {
        Data("s = { id = \"1\", title = \"\(titulo)\", type = \"LocalizedAdjustmentPreset\", value = { \(valores) }, version = 0 }".utf8)
    }
    func xmp(_ campos: String) -> Data {
        Data("""
        <x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" \(campos)/></rdf:RDF></x:xmpmeta>
        """.utf8)
    }
    do {
        let pack = d.appendingPathComponent("origen/Pack de retrato"), c = CarpetaPresets(d.appendingPathComponent("Presets"))
        try fm.createDirectory(at: pack, withIntermediateDirectories: true)
        try lua("Ojos", "exposure2012 = 0.2, clarity2012 = 0.1, moire = 0.5").write(to: pack.appendingPathComponent("a.lrtemplate"))
        try xmp("crs:PresetType=\"Local\" crs:LocalTexture=\"-0.4\"").write(to: pack.appendingPathComponent("Piel.xmp"))
        try xmp("crs:Contrast2012=\"+20\"").write(to: pack.appendingPathComponent("Calle.xmp"))
        try lua("Nada", "exposure2012 = 0").write(to: pack.appendingPathComponent("nada.lrtemplate"))
        let r = c.importar([pack])
        exige(r.nuevos == ["Calle"] && c.lista().presets.map(\.nombre) == ["Calle"], "el de la foto, a su carpeta: \(r)")
        exige(r.deMascara.map { "\($0.carpeta)/\($0.nombre)" }.sorted() == ["Pack de retrato/Ojos", "Pack de retrato/Piel"], "los de máscara: \(r.deMascara)")
        exige(r.deMascara.first { $0.nombre == "Ojos" }?.ajustes == ["exposure": 0.8, "clarity": 10] && r.deMascara.first { $0.nombre == "Piel" }?.ajustes == ["texture": -40],
              "sus valores: \(r.deMascara)")
        exige(r.perdido == ["Ojos": ["Muaré"]] && r.fallos == ["«nada»: no ajusta nada"], "lo que no se trae y lo que falla: \(r)")
        // Uno puesto a mano en la carpeta de los presets se dice, no se calla.
        try fm.copyItem(at: pack.appendingPathComponent("Piel.xmp"), to: c.url.appendingPathComponent("Piel.xmp"))
        let l = c.lista()
        exige(l.presets.count == 1 && l.fallos.count == 1 && l.fallos[0].contains("Piel.xmp") && l.fallos[0].contains("máscara"), "puesto a mano: \(l)")

        // En la biblioteca: dos veces es una; con otros valores, un número; y la carpeta se elimina con todo.
        let b = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path)
        _ = try b.crearAjustesMascara("Piel", ["texture": 15])
        func importar() throws -> [Bool] { try r.deMascara.map { try b.importarAjustesMascara($0.nombre, $0.ajustes, carpeta: $0.carpeta) } }
        exige(try importar() == [true, true] && importar() == [false, false], "dos veces no es una")
        let lista = try b.ajustesMascara()
        exige(lista.map(\.nombre) == ["Ojos", "Piel", "Piel 2"] && lista.map(\.carpeta) == ["Pack de retrato", nil, "Pack de retrato"] && lista[1].ajustes == ["texture": 15],
              "no se pisan: \(lista)")
        exige(try b.importarAjustesMascara(" Ojos ", ["hue": 5], carpeta: "  ") && b.ajustesMascara().first { $0.nombre == "Ojos 2" }?.carpeta == nil, "un nombre con espacios")
        let menu = AjustesMascara.porCarpetas(try b.ajustesMascara())
        exige(menu.map(\.carpeta) == [nil, "Pack de retrato"] && menu.map { $0.dentro.map(\.nombre) } == [["Ojos 2", "Piel"], ["Ojos", "Piel 2"]], "el menú: \(menu)")
        // Cambiarlos o renombrarlos no los saca de su carpeta.
        guard let ojos = menu.last?.dentro.first else { return exige(false, "sin carpeta") }
        exige(try b.cambiarAjustesMascara(ojos.id, ["temp": 9]).carpeta == "Pack de retrato" && b.renombrarAjustesMascara(ojos.id, a: "Mirada").carpeta == "Pack de retrato", "pierde su carpeta")
        try b.borrarCarpetaAjustesMascara("Pack de retrato")
        let quedan = try b.ajustesMascara().map(\.nombre)
        exige(quedan == ["Ojos 2", "Piel"], "al eliminar la carpeta quedan \(quedan)")
    } catch { exige(false, "ajustes de Lightroom: \(error)") }
}
