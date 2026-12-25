import AppKit
import CedarKit

/// Lo que mide el cuentagotas del balance (T095, DT139), por la app: el cuadro que sigue al puntero, [ y ], y un botón gris que con el
/// cuadro de siempre no se lee. La foto no cabe en la ventana: el cuadro va en píxeles suyos, y no en los de lo que se ve.
extension Guion {
    func cuentagotasT095(_ m: Modelo) async {
        let u = dir.appendingPathComponent("boton.tif"), (ancho, alto, medio) = (3600, 600, 6)
        guard let w = ventanaApp,
              let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: ancho, pixelsHigh: alto, bitsPerSample: 8, samplesPerPixel: 3, hasAlpha: false, isPlanar: false,
                                         colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0), let px = rep.bitmapData else { return exige(false, "cuentagotas: sin foto") }
        for y in 0..<alto { for x in 0..<ancho {
            let boton = abs(x - ancho / 2) <= medio && abs(y - alto / 2) <= medio
            for (c, v) in (boton ? [150, 128, 100] : [160, 40, 45]).enumerated() { px[y * rep.bytesPerRow + x * 3 + c] = UInt8(v) }
        } }
        do { try rep.tiffRepresentation?.write(to: u) } catch { return exige(false, "cuentagotas: \(error)") }
        await m.importar([u])
        guard let f = m.fotos.first(where: { $0.nombre == "boton.tif" }), let s = try? SesionMotor(ruta: u.path) else { return exige(false, "cuentagotas: no entra") }
        let (espacio, desplegadas) = (m.espacio, m.desplegadas)
        defer { (m.espacio, m.desplegadas) = (espacio, desplegadas) }
        m.espacio = .darkroom
        m.desplegadas = ["luz", "color"]
        await m.seleccionar(f.id)
        exige(await esperar(tope: 8) { m.seleccion == f.id && m.editada != nil && m.revelado != nil } != nil, "cuentagotas: la foto no se abre")
        await finDeEvento("cuentagotas, abierta")
        guard let partida = m.revelado, m.tamanoCuentagotas == 2 else { return exige(false, "cuentagotas: no empieza en el tamaño de siempre (\(m.tamanoCuentagotas))") }

        w.makeFirstResponder(nil)
        tecla("w", 13, w)
        exige(await esperar(tope: 3) { m.cuentagotas == .balance && self.lienzo()?.cuadro != nil } != nil, "cuentagotas: en la mano y sin cuadro")
        guard let l = lienzo() else { return exige(false, "cuentagotas: sin lienzo") }
        // El inspector, donde sale lo que mide: encima de los deslizadores del balance.
        m.elegirControl("wb.tint", traer: true)
        exige(await esperar(tope: 4) { self.leido(w.contentView).contains { $0.texto.contains("Matiz") } } != nil, "cuentagotas: el balance no llega a la vista")
        w.makeFirstResponder(nil)
        // El ratón de verdad puede estar encima: mientras dura, el lienzo sólo oye al guion.
        let suya = l.trackingAreas.first { $0.owner === l.seguidor }
        if let z = suya { l.removeTrackingArea(z) }
        defer { if let z = suya { l.addTrackingArea(z) } }
        func puntero(_ x: Double, _ y: Double) {
            let en = l.convert(NSPoint(x: x * l.bounds.width, y: y * l.bounds.height), to: nil)
            if let e = NSEvent.mouseEvent(with: .mouseMoved, location: en, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                          context: nil, eventNumber: 0, clickCount: 0, pressure: 0) { l.seguidor.mouseMoved(with: e) }
        }
        /// El cuadro del lienzo, en píxeles de la foto.
        func enPixeles() -> Double { Double((l.cuadro ?? 0) / l.bounds.width) * Double(ancho) }
        /// Lo dibujado encima de la foto, a `dx` cuadros del puntero: 0 en medio y 0,5 en el borde.
        func tinta(_ dx: CGFloat, _ lado: Int) -> CGFloat {
            guard let e = l.subviews.first(where: { $0 is EncimaVisor }), !e.isHidden, let p = l.punteroCuadro else { return -1 }
            let ancho = max(CGFloat(lado) / w.backingScaleFactor, 5 / (l.enclosingScrollView?.magnification ?? 1))
            let z = CGRect(x: p.x * l.bounds.width + dx * ancho - 1, y: p.y * l.bounds.height - 1, width: 2, height: 2)
            guard let rep = e.bitmapImageRepForCachingDisplay(in: z) else { return -1 }
            e.cacheDisplay(in: z, to: rep)
            return rep.colorAt(x: rep.pixelsWide / 2, y: rep.pixelsHigh / 2)?.alphaComponent ?? -1
        }
        func mide(_ lado: Int, _ que: String) async {
            exige(await esperar(tope: 3) { abs(enPixeles() - Double(lado)) < 0.01 } != nil, "cuentagotas, \(que): el cuadro mide \(enPixeles()) y no \(lado)")
            exige(m.letreroCuentagotas?.contains("Mide \(lado) × \(lado) píxeles") == true, "cuentagotas, \(que): el letrero dice «\(m.letreroCuentagotas ?? "-")»")
            exige(tinta(0.5, lado) > 0.9 && tinta(-0.5, lado) > 0.9 && tinta(0, lado) == 0 && tinta(1, lado) == 0,
                  "cuentagotas, \(que): dibujado en los bordes \(tinta(-0.5, lado)) y \(tinta(0.5, lado)), en medio \(tinta(0, lado)) y fuera \(tinta(1, lado))")
            // La línea entera, que el letrero también lo dice; y Vision lee una equis donde pone ×.
            let texto = await esperar(tope: 3) { self.leido(w.contentView).contains { $0.texto.replacingOccurrences(of: "×", with: "x") == "Mide \(lado) x \(lado) píxeles" } }
            exige(texto != nil, "cuentagotas, \(que): el inspector no dice \(lado) × \(lado), sino \(self.leido(w.contentView).map(\.texto).filter { $0.contains("ide") })")
        }
        puntero(0.3, 0.4)
        exige(l.punteroCuadro.map { hypot($0.x - 0.3, $0.y - 0.4) < 1e-3 } == true, "cuentagotas: el cuadro está en \(String(describing: l.punteroCuadro))")
        await mide(37, "el de siempre")
        // Pinchado con el de siempre, el botón se pierde en el abrigo.
        guard let conElDeSiempre = try? s.elegirBalance(partida, x: 0.5, y: 0.5).documento, let conElPequeno = try? s.elegirBalance(partida, x: 0.5, y: 0.5, parte: 0.002).documento,
              conElDeSiempre != conElPequeno else { return exige(false, "cuentagotas: los dos tamaños dan lo mismo y no se prueba nada") }
        for _ in 0..<3 { tecla("]", 30, w) }
        await mide(145, "] hasta el tope")
        exige(m.tamanoCuentagotas == 4, "cuentagotas: ] se pasa del tope (\(m.tamanoCuentagotas))")
        puntero(0.5, 0.5)
        await capturar("79b_cuentagotas_grande")
        for _ in 0..<6 { tecla("[", 33, w) }
        await mide(7, "[ hasta el tope")
        exige(m.tamanoCuentagotas == 0 && m.cuentagotas == .balance && m.revelado == partida, "cuentagotas: [ se pasa del tope, lo suelta o cambia la foto")
        m.zoom(.cien)
        _ = await esperar(tope: 3) { l.enclosingScrollView?.magnification == 1 }
        await finDeEvento("cuentagotas, de cerca")
        puntero(0.5, 0.5)
        await capturar("79c_cuentagotas_pequeno")
        m.zoom(.ajustar)
        await finDeEvento("cuentagotas, entera")
        let fallo = clicEnVisor(0.5, 0.5) { m.revelado != partida }
        exige(await esperar(tope: 5) { m.revelado != partida } != nil && m.revelado == conElPequeno,
              "cuentagotas: con el cuadro pequeño no sale lo del botón (\(fallo ?? "se pulsó"), nota \(m.notaCuentagotas ?? "-"), como con el de siempre: \(m.revelado == conElDeSiempre))")
        exige(await esperar(tope: 3) { m.cuentagotas == nil && l.cuadro == nil } != nil, "cuentagotas: al soltarlo queda el cuadro")
        undo?.undo()
        await finDeEvento("cuentagotas, deshecho")
        exige(m.revelado == partida, "cuentagotas: deshacer no lo deja como estaba")
        // Se recuerda; y sin él en la mano, los corchetes no lo cambian.
        exige(UserDefaults.standard.object(forKey: Modelo.claveCuentagotas) as? Int == 0, "cuentagotas: el tamaño no se guarda")
        tecla("]", 30, w)
        exige(m.tamanoCuentagotas == 0, "cuentagotas: ] lo cambia sin tenerlo en la mano")
        m.tamanoCuentagotas = 2
        paso("cuentagotas_t095", [:])
    }
}
