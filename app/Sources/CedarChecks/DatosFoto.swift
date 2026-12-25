import CedarKit
import Foundation
import ImageIO

/// T018: la fecha como se escribe, el borrador de varias fotos y lo que sale en el fichero, leído con ImageIO.
func comprobarDatosFoto() throws {
    seccion("datos de la foto (T018): la fecha como se escribe, sin inventar lo que no se dice")
    for (s, iso) in [
        ("1987", "1987"), ("6/1987", "1987-06"), ("06/1987", "1987-06"), ("21/6/1987", "1987-06-21"), ("1987-06-21", "1987-06-21"), ("1987/6/21", "1987-06-21"),
        ("21-6-1987", "1987-06-21"), ("21/6/1987 19:05", "1987-06-21T19:05:00"), ("21/6/1987, 9:05", "1987-06-21T09:05:00"), ("1987-06-21T19:05:07", "1987-06-21T19:05:07"),
        ("29/2/1988", "1988-02-29"),
    ] as [(String, String)] {
        exige(FechaEscrita.iso(s) == iso, "«\(s)» se entiende como \(FechaEscrita.iso(s) ?? "nada") y es \(iso)")
    }
    for s in ["", "87", "6/87", "21/6/87", "29/2/1987", "31/4/1987", "13/1987", "0/1987", "21/13/1987", "junio de 1987", "1987 19:05", "6/1987 19:05", "21/6/1987 24:00",
              "21/6/1987 19", "21/6/1987 19:65", "21/6/1987 19:05 h", "1/2/3/1987", "/6/1987", "21/6/19870", "1700", "٢١/٦/١٩٨٧", "-1987", "21/6-1987"] {
        exige(FechaEscrita.iso(s) == nil, "«\(s)» se entiende como \(FechaEscrita.iso(s) ?? "")")
    }
    // Ida y vuelta: lo que se enseña de una fecha guardada se vuelve a entender igual (el motor le pone las cero a un día sin hora).
    var g = SystemRandomNumberGenerator()
    var rota: String?
    for _ in 0..<4_000 {
        let a = Int.random(in: 1800...2100, using: &g), mes = Int.random(in: 1...12, using: &g), d = Int.random(in: 1...28, using: &g)
        let h = Int.random(in: 0..<24, using: &g), mi = Int.random(in: 0..<60, using: &g), se = [0, Int.random(in: 0..<60, using: &g)].randomElement(using: &g)!
        let dia = String(format: "%04d-%02d-%02d", a, mes, d), hora = String(format: "%02d:%02d:%02d", h, mi, se)
        for iso in [String(a), String(dia.prefix(7)), dia + "T" + hora] {
            let vuelta = FechaEscrita.iso(FechaEscrita.texto(iso))
            if vuelta != iso, !(hora == "00:00:00" && vuelta == dia) { rota = rota ?? "\(iso) → \(FechaEscrita.texto(iso)) → \(vuelta ?? "nada")" }
        }
    }
    exige(rota == nil, "la fecha no vuelve igual: \(rota ?? "")")
    exige(FechaEscrita.texto("1987-06-21T00:00:00") == "21/6/1987", "un día sin hora se enseña «\(FechaEscrita.texto("1987-06-21T00:00:00"))»")

    seccion("datos de la foto: con varias, sólo cambia lo que se toca")
    func con(_ id: Int64, _ d: [String: String]) -> Foto {
        var o = try! JSONSerialization.jsonObject(with: JSONEncoder().encode(foto(id))) as! [String: Any]
        o["info"] = d
        return try! JSONDecoder().decode(Foto.self, from: JSONSerialization.data(withJSONObject: o))
    }
    let tres = [con(1, ["title": "Playa", "artist": "Ana", "captured": "1987-06"]), con(2, ["title": "Puerto", "artist": "Ana", "captured": "1987-06"]), foto(3)]
    var b = BorradorDatos(Array(tres.prefix(2)))
    exige(b.distintos == [.titulo] && b[.titulo].isEmpty && b[.autor] == "Ana" && b[.fecha] == "6/1987", "abre con \(b.textos), distintos \(b.distintos)")
    exige(b.pista(.titulo, fichero: nil) == "varios" && b.pista(.camara, fichero: nil).isEmpty, "las pistas")
    exige(try b.cambios().isEmpty, "sin tocar nada, cambian")
    b[.camara] = " Nikon FM2 "
    b[.autor] = ""
    var c = try b.cambios()
    exige(c.map(\.foto) == [1, 2] && c.allSatisfy { $0.despues.camera == "Nikon FM2" && $0.despues.artist == nil && $0.despues.captured == "1987-06" }
          && c.map(\.despues.title) == ["Playa", "Puerto"], "cambian \(c)")
    b[.titulo] = "x"
    b[.titulo] = ""
    exige(try b.cambios().map(\.despues.title) == ["Playa", "Puerto"], "escribir y borrar en un campo de varios los vacía")
    b[.titulo] = "Verano"
    exige(try b.cambios().map(\.despues.title) == ["Verano", "Verano"], "un título para las dos")
    b[.fecha] = "31/6/1987"
    exige(!b.fechaEntendida.vale && ((try? b.cambios()) == nil), "guarda el 31 de junio")
    b.error = "no vale"
    b[.fecha] = "31/6/1987"
    exige(b.error == "no vale", "el aviso se va sin que cambie nada")
    b[.fecha] = "21/6/1987 19:05"
    exige(b.error == nil, "el aviso se queda al corregirlo")
    exige(b.fechaEntendida.vale && b.fechaEntendida.dicha == "21 jun 1987, 19:05", "la fecha se entiende «\(b.fechaEntendida.dicha)»")
    var mixta = BorradorDatos(tres)
    exige(mixta.distintos == [.titulo, .autor, .fecha], "con una sin nada, distintos \(mixta.distintos)")
    mixta[.autor] = "Ana"
    c = try mixta.cambios()
    exige(c.map(\.foto) == [3], "a las que ya lo dicen no se les toca: cambian \(c.map(\.foto))")

    seccion("datos de la foto: ImageIO los lee en lo exportado, y el original no cambia")
    let ruta = fixtures.appendingPathComponent("meta_camara.jpg"), antes = try Data(contentsOf: ruta)
    let s = try SesionMotor(ruta: ruta.path)
    let fichero = try s.toma()
    let sola = BorradorDatos([foto(1)])
    exige(sola.pista(.camara, fichero: fichero) == "Nikon FM2 (del fichero)" && sola.pista(.fecha, fichero: fichero) == "21 jun 2026, 19:05 (del fichero)", "pistas: \(sola.pista(.camara, fichero: fichero))")
    var d = DatosFoto()
    (d.title, d.caption, d.captured, d.camera, d.lens, d.artist, d.copyright) = ("Playa al alba", "Con marea baja", "1987-06-21T19:05", "Olympus OM-1", "Zuiko 50 mm f/1,8", "Ana Ñíguez", "© Ana")
    let suya = try s.toma(d)
    exige(suya.camara == "Olympus OM-1" && suya.exposicion == nil && suya.iso == nil && suya.fecha == "1987-06-21T19:05:00", "la ficha: \(suya.filas)")
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cedar-datos-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: dir) }
    let doc = try DocumentoRevelado.neutro()
    for (formato, ext) in [("jpeg", "jpg"), ("tiff", "tif")] {
        let receta = RecetaExportacion(nombre: "x", parametros: "{\"format\":\"\(formato)\",\"longEdge\":200,\"naming\":\"{title} {date:%Y}\"}")
        _ = try exportarLote([(ruta.path, doc), (ruta.path, doc)], a: dir.path, receta: receta, datos: [d])
        let u = dir.appendingPathComponent("Playa al alba 1987.\(ext)")
        guard let f = CGImageSourceCreateWithURL(u as CFURL, nil), let p = CGImageSourceCopyPropertiesAtIndex(f, 0, nil) as? [CFString: Any] else {
            exige(false, "\(formato): no está \(u.lastPathComponent): \((try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? [])")
            continue
        }
        let t = p[kCGImagePropertyTIFFDictionary] as? [CFString: Any] ?? [:], e = p[kCGImagePropertyExifDictionary] as? [CFString: Any] ?? [:]
        let lee = [t[kCGImagePropertyTIFFModel], t[kCGImagePropertyTIFFArtist], t[kCGImagePropertyTIFFCopyright], t[kCGImagePropertyTIFFImageDescription],
                   e[kCGImagePropertyExifDateTimeOriginal], e[kCGImagePropertyExifLensModel]].map { $0 as? String ?? "-" }
        exige(lee == ["Olympus OM-1", "Ana Ñíguez", "© Ana", "Con marea baja", "1987:06:21 19:05:00", "Zuiko 50 mm f/1,8"], "\(formato): ImageIO lee \(lee)")
        exige(t[kCGImagePropertyTIFFMake] == nil && e[kCGImagePropertyExifExposureTime] == nil && e[kCGImagePropertyExifFNumber] == nil
              && e[kCGImagePropertyExifISOSpeedRatings] == nil && p[kCGImagePropertyGPSDictionary] == nil, "\(formato): lleva datos de la cámara que copió: \(e)")
        // La segunda del lote no tiene nada escrito: sale con lo del fichero.
        let otra = dir.appendingPathComponent("Puerta del Sol 2026.\(ext)")
        let q = CGImageSourceCreateWithURL(otra as CFURL, nil).flatMap { CGImageSourceCopyPropertiesAtIndex($0, 0, nil) as? [CFString: Any] }
        exige((q?[kCGImagePropertyTIFFDictionary] as? [CFString: Any])?[kCGImagePropertyTIFFModel] as? String == "Nikon FM2".components(separatedBy: " ").last
              || (q?[kCGImagePropertyTIFFDictionary] as? [CFString: Any])?[kCGImagePropertyTIFFModel] as? String == "Nikon FM2", "\(formato): la otra: \(String(describing: q?[kCGImagePropertyTIFFDictionary]))")
    }
    exige(try Data(contentsOf: ruta) == antes, "el original ha cambiado")

    let base = dir.appendingPathComponent("b.sqlite")
    let bib = try BibliotecaMotor(ruta: base.path)
    let f = try bib.anadir(s)
    exige(f.escrito == DatosFoto(), "una foto nueva trae \(f.escrito)")
    exige(try bib.escribir([(f.id, d)]).first?.escrito.title == "Playa al alba" && bib.fotos().first?.escrito.captured == "1987-06-21T19:05:00", "la biblioteca no lo guarda")
    let conOtra = try? bib.escribir([(f.id, DatosFoto()), (99, d)])
    exige(try conOtra == nil && bib.fotos().first?.escrito.title == "Playa al alba", "con una que no está, cambia la otra")
}
