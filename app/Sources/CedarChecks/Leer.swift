import AppKit
import CedarKit
import CoreGraphics
import Foundation

/// T086: leer la foto por CedarKit. Que los valores sean los de la exportada y la densidad la del negativo lo juzga el motor
/// (`tests/leer.rs`); aquí, que las marcas de la app caen donde está el dibujo, cómo se dice y qué se dice cuando no se puede.
func comprobarLeer() {
    seccion("leer la foto (T086): el puntero, los medidores y los datos de la toma")
    func pixel(_ img: CGImage, _ p: CGPoint, a: Int = 1) -> Bool {
        guard let d = img.dataProvider?.data, let b = CFDataGetBytePtr(d) else { return false }
        let (cx, cy) = (min(Int(p.x * Double(img.width)), img.width - 1), min(max(Int(p.y * Double(img.height)), 0), img.height - 1))
        for y in max(0, cy - a)...min(img.height - 1, cy + a) {
            for x in max(0, cx - a)...min(img.width - 1, cx + a) {
                let i = y * img.bytesPerRow + x * 4
                if b[i] != 26 || b[i + 1] != 26 || b[i + 2] != 26 { return true }
            }
        }
        return false
    }
    /// Lo que cambia la vista en los 3 × 3 píxeles que se promedian: en un filo, la media es un color que no está en la foto, y el
    /// medidor no tiene por qué llevarlo.
    func cambio(_ img: CGImage, _ x: Double, _ y: Double) -> Int {
        guard let d = img.dataProvider?.data, let b = CFDataGetBytePtr(d) else { return .max }
        let (cx, cy) = (Int(x * Double(img.width)), Int(y * Double(img.height)))
        return (0..<3).map { c in
            let v = (-1...1).flatMap { dy in (-1...1).map { dx in Int(b[min(max(cy + dy, 0), img.height - 1) * img.bytesPerRow + min(max(cx + dx, 0), img.width - 1) * 4 + c]) } }
            return v.max()! - v.min()!
        }.max()!
    }
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("srgb_q90.jpg").path)
        let doc = try DocumentoRevelado.neutro().fijando("light.exposure", 0.4)
        let g = try GuiasMedidores.delMotor()
        exige(g.colores.map(\.nombre) == ["R", "Mg", "B", "Cy", "G", "Yl"] && g.canales.count == 3 && g.canales[0][0] == 0 && g.canales[2][1] == 1, "las marcas: \(g)")
        do { _ = try s.leer(doc, x: 0.5, y: 0.5); exige(false, "se lee sin vista") } catch {
            exige(frase(error).contains("se está enseñando esta foto"), "sin vista dice «\(frase(error))»")
        }
        let vista = try s.revelar(doc, ladoMayor: 1200)
        try withExtendedLifetime(vista) {
            guard let onda = try s.dibujo(.onda, de: doc), let vector = try s.dibujo(.vectorscopio, de: doc) else { return exige(false, "no hay dibujo") }
            exige(try s.dibujo(.histograma, de: doc) == nil, "el histograma lo dibuja la app")
            var lisos = 0
            for k in 0..<40 {
                let x = (Double(k * 17 % 40) + 0.5) / 40, y = (Double(k * 23 % 40) + 0.5) / 40
                let l = try s.leer(doc, x: x, y: y)
                exige(l.densidad == nil, "una digital da densidad")
                guard cambio(vista, x, y) <= 12 else { continue }
                lisos += 1
                // El medidor sale de los 8 bits de la vista (Display P3): un color muy vivo pasa a sRGB con hasta 9 niveles de error
                // (medido con 400.000 colores, 24-dic). El valor que se lee, a 16 bits, no.
                let vivo = Double(l.punto.srgb.min()!) <= 0.3 * Double(l.punto.srgb.max()!)
                for (c, p) in g.enLaOnda(x: x, srgb: l.punto.srgb).enumerated() {
                    exige(pixel(onda, p, a: vivo ? 9 : 2), "en (\(x), \(y)) el canal \(c) no cae sobre la onda: \(l.punto.srgb)")
                }
                exige(pixel(vector, CGPoint(x: l.punto.vector[0], y: l.punto.vector[1]), a: 1), "en (\(x), \(y)) el punto no cae sobre el vectorscopio: \(l.punto)")
            }
            exige(lisos >= 25, "sólo \(lisos) de 40 puntos en zona lisa")
        }
        // El histograma en L*a*b* (T095): en una foto lisa, el pico de cada franja está donde lo que se lee bajo el puntero.
        for (nombre, color) in [("gris", [0.5, 0.5, 0.5]), ("piel", [0.8, 0.6, 0.5]), ("azul", [0, 0, 1]), ("verde", [0, 1, 0]), ("magenta", [1, 0, 1]), ("amarillo", [1, 1, 0])] {
            let u = FileManager.default.temporaryDirectory.appendingPathComponent("cedar_lab_\(UUID().uuidString).tif")
            defer { try? FileManager.default.removeItem(at: u) }
            guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 90, pixelsHigh: 60, bitsPerSample: 8, samplesPerPixel: 3, hasAlpha: false, isPlanar: false,
                                             colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0), let px = rep.bitmapData else { return exige(false, "sin foto lisa") }
            for i in 0..<(rep.bytesPerRow * 60) where i % rep.bytesPerRow < 270 { px[i] = UInt8((color[i % rep.bytesPerRow % 3] * 255).rounded()) }
            try rep.tiffRepresentation?.write(to: u)
            let s = try SesionMotor(ruta: u.path), neutro = try DocumentoRevelado.neutro()
            let vista = try s.revelar(neutro, ladoMayor: 0)
            try withExtendedLifetime(vista) {
                let h = try s.histogramaLab(de: neutro), lab = try s.leer(neutro, x: 0.5, y: 0.5).punto.lab
                for (b, v) in zip(h.bandas, lab) {
                    let k = b.alturas.indices.max { b.alturas[$0] < b.alturas[$1] }!
                    exige(b.alturas[k] == 1 && abs(b.sitio(Double(b.rango.lowerBound + k)) - b.sitio(v)) <= 1.5 / Double(b.rango.count),
                          "\(nombre), \(b.nombre): el pico está en \(b.rango.lowerBound + k) y el puntero lee \(v)")
                    // Los colores más vivos de sRGB caben: nada se queda fuera de lo que enseña.
                    exige(b.cuentas.reduce(0, +) == h.total && h.total > 0, "\(nombre), \(b.nombre): enseña \(b.cuentas.reduce(0, +)) píxeles de \(h.total)")
                }
            }
        }
        // Lo poco se ve, y en la luz lo quemado no aplasta lo demás.
        let h = HistogramaLab(l: [900] + Array(repeating: 0, count: 98) + [1, 400], a: Array(repeating: 0, count: 256), b: Array(repeating: 0, count: 256), total: 1301)
        exige(h.bandas[0].alturas[99] == 1 && h.bandas[0].alturas[100] == 1 && h.bandas[1].alturas.allSatisfy { $0 == 0 }, "las alturas: \(h.bandas[0].alturas.suffix(2))")
        exige(h.bandas[1].sitio(0) == 0.5 && h.bandas[0].sitio(0) == 0 && h.bandas[0].sitio(100) == 1 && h.bandas[2].sitio(-500) == 0, "los sitios")
        let filas = try SesionMotor(ruta: fixtures.appendingPathComponent("meta_camara.jpg").path).toma().filas
        exige(filas.map { "\($0.nombre): \($0.valor)" } == [
            "Cámara: Nikon FM2", "Objetivo: Nikkor 50mm f/1.8", "Focal: 50 mm", "Exposición: 1/250 s · f/8 · ISO 400",
            "Fecha: 21 jun 2026, 19:05", "Título: Puerta del Sol", "Pie: Prueba de metadatos", "Palabras clave: Madrid, carrete 7",
            "Autor: Laboratorio Cedar", "Derechos: © 2026 Laboratorio Cedar", "Ubicación: el fichero la lleva",
        ], "los datos: \(filas.map { "\($0.nombre): \($0.valor)" })")
        exige(try SesionMotor(ruta: fixtures.appendingPathComponent("gris_16.png").path).toma().filas.isEmpty, "un PNG sin datos dice algo")
        // T098: los ajustes de la cámara y la receta que son.
        let fuji = try SesionMotor(ruta: fixtures.appendingPathComponent("fuji_eggers.jpg").path).toma()
        exige(fuji.receta?.id == "fuji.eggers" && fuji.filas.first { $0.nombre == "Receta" }?.valor == "Eggers, con claridad 0 en vez de +3", "la receta de la foto: \(fuji.filas)")
        let ficha = try RecetaCamara.lista().first { $0.id == "fuji.eggers" }?.ajustes ?? []
        let suyos = fuji.ajustes_camara ?? []
        exige(suyos.count == 12 && suyos.filter { !ficha.contains($0) }.map(\.valor) == ["0"], "los ajustes de la foto: \(suyos)")
        exige(try SesionMotor(ruta: fixtures.appendingPathComponent("meta_camara.jpg").path).toma().receta == nil, "una Nikon lleva una receta de Fujifilm")

        func lee<T: Decodable>(_ t: T.Type, _ j: String) throws -> T { try JSONDecoder().decode(t, from: Data(j.utf8)) }
        let l = try lee(LecturaPunto.self, #"{"punto":{"srgb":[128,7,255],"lab":[53.4,-0.3,-12.6],"vector":[0.5,0.5]},"densidad":{"sobre_base":[0.456,-0.004,1.2],"sin_imagen":false,"elegida":true}}"#)
        exige(l.rgb == "R 128  G 7  B 255" && l.lab == "L* 53  a* 0  b* −13", "«\(l.rgb)», «\(l.lab)»")
        exige(l.densidad?.valores == "R 0,46  G 0,00  B 1,20", "«\(l.densidad?.valores ?? "-")»")
        let base = #""titulo":null,"pie":null,"palabras":[],"autor":null,"derechos":null,"ubicacion":false,"fecha":null,"camara":null,"objetivo":null"#
        let t = try lee(FichaToma.self, #"{"focal":55,"focal_35":83,"exposicion":1.3,"f":2.8,"iso":null,"compensacion":-0.67,"programa":3,"flash":true,"# + base + "}")
        exige(t.filas.map(\.valor) == ["55 mm (como 83 en 35 mm)", "1,3 s · f/2,8", "−0,7 EV", "prioridad a la abertura", "disparado"], "\(t.filas)")
        let v = try lee(FichaToma.self, #"{"focal":50,"focal_35":50,"exposicion":0.0020833333,"f":null,"iso":160,"compensacion":0,"programa":0,"flash":false,"# + base + "}")
        exige(v.filas.map(\.valor) == ["50 mm", "1/480 s · ISO 160", "no"], "\(v.filas)")
        // Lo que se escribe sobre la foto (T088): lo que se sabe, en su orden, y nada más.
        let cm = CGSize(width: 6240.4, height: 4159.6)
        for (nivel, tamano, toma, dice) in [
            (0, cm, t, []), (1, cm, nil, ["a.raf", "6240 × 4160"]), (1, nil, t, ["a.raf"]), (2, cm, nil, ["a.raf"]),
            (2, cm, t, ["a.raf", "1,3 s · f/2,8 · 55 mm (como 83 en 35 mm)"]), (2, nil, v, ["a.raf", "1/480 s · ISO 160 · 50 mm"]), (3, cm, t, []),
        ] as [(Int, CGSize?, FichaToma?, [String])] {
            let sale = FichaToma.sobreLaFoto(nivel, nombre: "a.raf", tamano: tamano, toma: toma)
            exige(sale == dice, "sobre la foto, \(nivel): \(sale) y no \(dice)")
        }
        // Lo que redondea, lo que lleva signo, y una fecha que no es una fecha. Las 2:30 del 8 de marzo de 2026 no existieron en Nueva
        // York: la hora de la cámara se dice tal cual, no la de ningún sitio.
        func suelta(_ campos: String) throws -> [String] {
            var d: [String: Any] = ["palabras": [String](), "ubicacion": false]
            for (k, x) in try JSONSerialization.jsonObject(with: Data("{\(campos)}".utf8)) as! [String: Any] { d[k] = x }
            return try JSONDecoder().decode(FichaToma.self, from: JSONSerialization.data(withJSONObject: d)).filas.map(\.valor)
        }
        for (campos, dice) in [
            (#""exposicion":0.0167"#, ["1/60 s"]), (#""exposicion":0"#, []), (#""exposicion":0,"iso":200"#, ["ISO 200"]), (#""compensacion":0.67"#, ["+0,7 EV"]),
            (#""fecha":"ayer""#, ["ayer"]), (#""fecha":"2026-03-08T02:30:00""#, ["8 mar 2026, 02:30"]),
        ] {
            let sale = try suelta(campos)
            exige(sale == dice, "\(campos) dice \(sale) y no \(dice)")
        }
    } catch { exige(false, "leer: \(error)") }
}
