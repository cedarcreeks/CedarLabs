import CedarKit
import CoreGraphics
import Foundation

/// T079: «Auto», el balance y su cuentagotas por CedarKit. Las cuentas las prueba `tests/automatico.rs`; aquí, que lleguen enteras, que lo
/// pinchado salga gris en la vista, y que la app se niegue justo donde se niega el motor.
func comprobarAutomatico() {
    seccion("automático (T079): la luz, el balance, su cuentagotas y cuánto se aplica, contra la vista revelada")
    do {
        let (w, h) = (240, 160)
        // una rampa de grises con una dominante naranja y un cuadro quemado, que no debe contar como gris (A9)
        let px = (0..<w * h).flatMap { i -> [UInt16] in
            let (x, y) = (i % w, i / w)
            if (100..<140).contains(x), (60..<100).contains(y) { return [65535, 65535, 65535, 65535] }
            let g = 0.10 + 0.35 * Double(x) / Double(w)
            return [g * 1.12, g, g * 0.80].map { UInt16(65535 * $0) } + [65535]
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("automatico-\(UUID().uuidString).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        let neutro = try DocumentoRevelado.neutro()
        exige(neutro.balanceOriginal, "sin tocar no es el de la cámara")

        // cuánto color tiene la vista en un punto: el canal mayor menos el menor, sobre el mayor
        let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
        func color(_ d: DocumentoRevelado, _ x: Double, _ y: Double) throws -> Double {
            let v = pixeles16(try s.revelar(d, ladoMayor: w, bits: 16), en: p3)
            let i = (Int(y * Double(h)) * w + Int(x * Double(w))) * 3
            let c = (0..<3).map { Double(v[i + $0]) }
            return (c.max()! - c.min()!) / c.max()!
        }
        let antes = try color(neutro, 0.25, 0.5)
        let b = try s.elegirBalance(neutro, x: 0.25, y: 0.5)
        let despues = try color(b.documento, 0.25, 0.5)
        exige(antes > 0.2 && despues < 0.01 && b.resto == nil, "lo pinchado tenía un \(antes) de color y le queda \(despues); resto \(String(describing: b.resto))")
        let mitad = try color(try b.documento.conBalance(parcial: 0.5, desde: neutro), 0.25, 0.5)
        exige(mitad > despues + 0.03 && mitad < antes - 0.03, "a la mitad queda \(mitad), entre \(despues) y \(antes)")
        exige(try b.documento.conBalance(parcial: 1, desde: neutro) == b.documento && b.documento.conBalance(parcial: 0, desde: neutro) == neutro, "el todo y el nada")
        exige(try !b.documento.balanceOriginal && b.documento.conBalanceOriginal() == neutro, "volver al de la cámara")
        exige(try color(try s.automatico(.balance, en: neutro), 0.25, 0.5) < 0.05, "el automático no quita la dominante de una rampa de grises")

        let luz = try s.automatico(.luz, en: neutro)
        exige(luz != neutro && luz.balanceOriginal, "«Auto» no toca la luz, o toca el balance")
        exige(try s.automatico(.luz, en: luz) == luz, "«Auto» dos veces no es una")
        // T100: con dominante, el balance y la luz medida con él.
        let todo = try s.automatico(.luzYBalance, en: neutro)
        exige(try todo == s.automatico(.luz, en: s.automatico(.balance, en: neutro)) && !todo.balanceOriginal && s.automatico(.luzYBalance, en: todo) == todo,
              "la luz y el balance en una orden no son las dos, o dos veces no es una")
        let bn = try s.automatico(.mezcla, en: neutro)
        exige(bn != neutro && bn.json().contains("\"treatment\":\"bw\""), "la mezcla automática no pasa la foto a blanco y negro")

        // En lo quemado, por qué no; y en ningún caso un documento.
        do {
            _ = try s.elegirBalance(neutro, x: 0.5, y: 0.5)
            exige(false, "leyó un color en lo quemado")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida && frase(e).contains("quemada"), "en lo quemado: «\(frase(e))»") }

        // La app se niega donde se niega el motor, y sólo ahí.
        var negados = 0
        for material in ["digital", "positive_colour", "negative_colour", "negative_bw"] {
            var d = try neutro.conMaterial(material)
            if material.hasPrefix("negative") { d = try s.medirNegativo(d) }
            for q in Automatico.allCases {
                let motor = (try? s.automatico(q, en: d)) != nil
                exige(motor == (q.motivo(en: material) == nil), "\(q) en \(material): el motor \(motor ? "lo hace" : "se niega") y la app dice «\(q.motivo(en: material) ?? "sí")»")
                if !motor { negados += 1 }
            }
        }
        exige(negados == 7, "se niega en \(negados) de 16 casos, y eran 7")
    } catch { exige(false, "automático: \(error)") }
}
