import CedarKit
import CoreGraphics
import Foundation

/// T081: el color por punto y la mezcla desde la foto por CedarKit. Que cada orden haga lo que hace Lightcraft, y con qué precisión, lo
/// juzga el motor (`tests/color_punto.rs`); aquí, que lo que se coge, se ve y se arrastra desde Swift sea eso.
func comprobarColorPunto() async {
    seccion("color por punto (T081): coger, ver hasta dónde llega, quitar y arrastrar la mezcla sobre la foto")
    do {
        // seis colores y un gris, en franjas
        let franjas: [[UInt16]] = [[52000, 12000, 9000], [52000, 32000, 8000], [48000, 47000, 9000], [11000, 42000, 13000], [10000, 16000, 50000], [42000, 11000, 45000], [30000, 30000, 30000]]
        let (w, h) = (700, 80)
        let px = (0..<w * h).flatMap { i -> [UInt16] in franjas[i % w / 100] + [65535] }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("color-\(UUID().uuidString).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path), neutro = try DocumentoRevelado.neutro()
        func en(_ k: Int) -> Double { (Double(k) + 0.5) / 7 }
        /// El color del centro de cada franja, tal como se ve.
        func franjasDe(_ img: CGImage) -> [[Int]] {
            guard let d = img.dataProvider?.data as Data? else { return [] }
            return (0..<7).map { k in (0..<3).map { Int(d[h / 2 * img.bytesPerRow + (k * 100 + 50) * 4 + $0]) } }
        }
        func gris(_ c: [Int]) -> Bool { (c.max() ?? 0) - (c.min() ?? 255) <= 2 }
        let foto = franjasDe(try s.revelar(neutro, ladoMayor: 0))
        let vacia = try neutro.vistaPuntosColor()
        exige(vacia.puntos.isEmpty && vacia.maximo == 8 && vacia.motivo == nil, "una foto sin tocar ya lleva colores cogidos")

        for k in 0..<6 {
            let c = try s.color(en: neutro, x: en(k), y: 0.5), d = try neutro.cogiendo(c), v = try d.vistaPuntosColor()
            exige(c.bandas.isEmpty && v.puntos.count == 1 && v.puntos[0].neutro && v.puntos[0].color == v.puntos[0].queda, "color \(k): recién cogido ya cambia algo")
            exige(try franjasDe(s.revelar(d, ladoMayor: 0)) == foto, "color \(k): cogerlo cambia la foto")
            exige(try d.sinColor(0) == neutro, "color \(k): quitarlo no la deja como estaba")
            // lo que alcanza: él como está, lo que queda lejos en gris y más oscuro
            let alcance = franjasDe(try s.revelarAlcance(d, punto: 0, ladoMayor: 0))
            exige(zip(alcance[k], foto[k]).allSatisfy { abs($0 - $1) <= 1 }, "color \(k): en su alcance sale \(alcance[k]), y es \(foto[k])")
            exige(gris(alcance[6]) && (alcance[6].max() ?? 255) < (foto[6].min() ?? 0) * 6 / 10 && gris(alcance[(k + 3) % 6]), "color \(k): lo que no alcanza sale \(alcance[6]) y \(alcance[(k + 3) % 6])")
            // por donde lo pide la app, lo mismo
            let r = Revelador(sesion: s).pedirVista(d, ladoMayor: 0, encima: .alcance(0))
            exige(try await r.value.map { franjasDe($0.imagen) } == alcance, "color \(k): la vista que pide la app no es la del alcance")
            // movido, cambia él y no el gris ni el de enfrente
            let m = try d.fijando("pointColor.0.lumShift", 60).fijando("pointColor.0.hueShift", 80), t = franjasDe(try s.revelar(m, ladoMayor: 0))
            exige(zip(t[k], foto[k]).contains { abs($0 - $1) > 12 } && t[6] == foto[6] && t[(k + 3) % 6] == foto[(k + 3) % 6], "color \(k): moverlo deja \(t[k]) de \(foto[k]), o toca otros")
            let q = try m.vistaPuntosColor().puntos[0]
            exige(!q.neutro && q.color == v.puntos[0].color && zip(q.queda, q.color).contains { abs($0 - $1) > 0.03 }, "color \(k): la muestra no dice en qué se convierte")
        }

        // Los deslizadores: cuáles dicen hasta dónde llega, que son los que se mueven viendo el alcance.
        let c0 = try s.color(en: neutro, x: en(0), y: 0.5)
        let controles = try neutro.cogiendo(c0).vistaPuntosColor().puntos[0].controles
        exige(controles.count == 8 && controles.allSatisfy { ControlInspector.esDePunto($0.id) }, "los deslizadores de un color son \(controles.map(\.id))")
        exige(controles.filter { ControlInspector.esDeAlcance($0.id) }.map(\.id) == ["range", "hueRange", "satRange", "lumRange"].map { "pointColor.0.\($0)" }, "los del alcance son \(controles.filter { ControlInspector.esDeAlcance($0.id) }.map(\.id))")
        exige(!ControlInspector.esDeAlcance("mask.range") && !ControlInspector.esDePunto("mixer.red.hue"), "otros deslizadores pasan por los de un color")

        // Ocho caben; el noveno dice qué hacer. En blanco y negro, por qué no actúan.
        var ocho = neutro
        for k in 0..<8 { ocho = try ocho.cogiendo(s.color(en: ocho, x: en(k % 6), y: 0.5)) }
        exige(try ocho.vistaPuntosColor().puntos.count == 8, "no caben ocho")
        // Con varios, cada orden y cada vista van al suyo.
        let todos = try ocho.vistaPuntosColor().puntos.map(\.color), sinEl = try ocho.sinColor(2).vistaPuntosColor().puntos.map(\.color)
        exige(sinEl == Array(todos[..<2] + todos[3...]), "quitar el tercero quita otro")
        let suya = franjasDe(try s.revelarAlcance(ocho, punto: 2, ladoMayor: 0))
        let pedida = try await Revelador(sesion: s).pedirVista(ocho, ladoMayor: 0, encima: .alcance(2)).value.map { franjasDe($0.imagen) }
        exige(suya[2] == foto[2] && gris(suya[0]) && pedida == suya, "el alcance del tercero es el de otro: \(suya)")
        do { _ = try ocho.cogiendo(c0); exige(false, "cabe un noveno") } catch { exige("\(error)".contains("quita uno"), "el noveno dice \(error)") }
        do { _ = try s.revelarAlcance(neutro, punto: 0, ladoMayor: 0); exige(false, "se ve el alcance de un color que no hay") } catch {}
        let bn = try neutro.cogiendo(c0).conBlancoYNegro(true)
        exige(try bn.vistaPuntosColor().motivo?.contains("blanco y negro") == true && neutro.vistaPuntosColor().motivo == nil, "en blanco y negro no dice por qué no actúan")

        // Arrastrar: la banda del color y su vecina, desde donde se empezó; a cero, como estaba; y sin pasar del tope.
        for que in ArrastreColor.allCases {
            let c = try s.color(en: neutro, x: en(3), y: 0.5, arrastre: que)
            exige(!c.bandas.isEmpty && c.bandas.count <= 2 && c.bandas.allSatisfy { $0.id.hasSuffix(".\(que.rawValue)") } && c.bandas.contains { $0.peso == 1 }, "\(que): mueve \(c.bandas)")
            let d = try neutro.arrastrando(que, c, 20)
            for b in c.bandas {
                let v = try d.valor(b.id)
                exige(abs(v - 20 * b.peso) < 1e-6, "\(que): \(b.id) queda en \(v)")
            }
            exige(try neutro.arrastrando(que, c, 0) == neutro && d.arrastrando(que, c, -20) == neutro, "\(que): volver no deja la foto como estaba")
            exige(try neutro.arrastrando(que, c, 1e4).valor(c.bandas.first { $0.peso == 1 }!.id) == 100, "\(que): pasa del tope")
            do { _ = try s.color(en: neutro, x: en(6), y: 0.5, arrastre: que); exige(false, "\(que): arrastra un gris") } catch { exige("\(error)".contains("gris"), "un gris dice \(error)") }
        }
        let cb = try s.color(en: bn, x: en(3), y: 0.5, arrastre: .luminancia)
        exige(cb.bandas.allSatisfy { $0.id.hasPrefix("bw.") }, "en blanco y negro mueve \(cb.bandas)")
    } catch { exige(false, "color por punto: \(error)") }
}
