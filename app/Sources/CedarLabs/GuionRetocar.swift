import AppKit
import CedarKit

extension Guion {
    /// Un negativo color sintético con motas y una pelusa en sitios sabidos (0.5, DT085): base naranja, una rampa suave y algo
    /// de grano; lo que tapa la luz sube 0,5 la densidad de los tres canales.
    static let motasDePrueba: [(x: Double, y: Double)] = [(200, 160), (420, 560), (640, 260), (860, 600), (1010, 180)]
    /// Un punto cada medio píxel: con menos queda en puntos sueltos. Fina, como las de verdad (5 píxeles): el detector toma
    /// por una línea de la foto la que es larga y ancha.
    static let pelusaDePrueba: [(x: Double, y: Double)] = (0...360).map { (i: Int) -> (x: Double, y: Double) in
        let k = Double(i) / 12
        return (x: 520 + 6 * k, y: 420 + 30 * sin(k / 7))
    }

    private func escribirNegativoSucio(_ url: URL) throws -> Bool {
        let (w, h) = (1200, 800)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        var azar: UInt64 = 88_172_645_463_325_252
        let base: [Double] = [0.9, 0.5, 0.3]
        for y in 0..<h {
            for x in 0..<w {
                azar ^= azar << 13
                azar ^= azar >> 7
                azar ^= azar << 17
                let (fx, fy) = (Double(x), Double(y))
                var tapa = Self.motasDePrueba.contains { hypot(fx - $0.x, fy - $0.y) <= 4 }
                if fy > 370, fy < 470, fx > 510, fx < 710, !tapa {
                    tapa = Self.pelusaDePrueba.contains { hypot(fx - $0.x, fy - $0.y) <= 2 }
                }
                let grano: Double = 0.03 * (Double(azar % 1000) / 1000 - 0.5)
                let d: Double = 0.05 + 0.35 * fx / 1200 + grano + (tapa ? 0.5 : 0)
                let luz: Double = pow(10, -d)
                // el valor de pantalla (gamma 2,2) de cada canal
                for c in 0..<3 {
                    let v: Double = pow(base[c] * luz, 1 / 2.2)
                    px[y * rep.bytesPerRow + x * 3 + c] = UInt8(255 * v)
                }
            }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    /// La herramienta de retocar, conducida como la persona: buscar, revisar, quitar una con un clic, las demás de una vez,
    /// pintar encima de algo, borrar un retoque y deshacerlo todo. Lo que queda en el documento es lo que da el motor.
    func retocarDT085(_ m: Modelo) async {
        let url = dir.appendingPathComponent("negativo_con_motas.tif")
        do { exige(try escribirNegativoSucio(url), "no se pudo hacer el negativo de prueba") } catch { return exige(false, "\(error)") }
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == "negativo_con_motas.tif" }), m.seleccion == foto.id else {
            return exige(false, "el negativo con motas no se importó (aviso: \(m.aviso ?? "-"))")
        }
        m.espacio = .darkroom
        m.zoom(.ajustar)
        _ = await esperar { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar { m.revelado?.material == "digital" }
        // En una foto digital no se busca.
        m.herramientaRetocar = true
        exige(!m.sePuedeBuscarMotas, "se ofrece buscar motas en una foto digital")
        m.herramientaRetocar = false
        exige(await elegirEnMenu("Digital", "Negativo color (C-41)"), "el menú del material no ofrece el negativo color")
        _ = await esperar { !m.midiendo && m.revelado?.eleccionesNegativo?.preset != nil }
        await finDeEvento("material DT085")
        guard let inicial = m.revelado, let w = ventanaApp else { return exige(false, "sin revelado o sin ventana") }
        // Q abre la herramienta, también si su opción se quedó desactivada: SwiftUI sólo pone al día un menú al abrirlo, y
        // mirar «Vista» sin foto y abrir una dejaba muertas R y Q (23-dic; así llega este guion cuando corre solo).
        opcionDeMenu("Quitar motas y retocar")?.isEnabled = false
        tecla("q", 12, w)
        exige(await esperar(tope: 5) { m.herramientaRetocar && self.lienzo()?.retoque != nil } != nil, "Q no abrió la herramienta de retocar: abierta \(m.herramientaRetocar), capa \(lienzo()?.retoque != nil), foco \(String(describing: w.firstResponder.map { type(of: $0) })), \(estadoMenusG3())")
        let boton = pulsar("Buscar motas", en: w) { m.buscarMotas() }
        let halladas = await esperar(tope: 10) { m.motas.count == 6 && !m.buscandoMotas } != nil
        exige(halladas, "se proponen \(m.motas.count) motas y son 6 (aviso: \(m.aviso ?? "-"))")
        exige(m.revelado == inicial, "buscar cambió el documento")
        guard halladas, let l = lienzo() else { return }
        await capturar("18_motas_propuestas")
        // El punto del lienzo de un punto del escaneo (sin recorte ni giro).
        let en = { (p: (x: Double, y: Double)) in CGPoint(x: (p.x + 0.5) / 1200 * l.bounds.width, y: (p.y + 0.5) / 800 * l.bounds.height) }
        // ⌥ y clic en una: se descarta, y el documento sigue igual.
        let q0 = en(Self.motasDePrueba[0])
        exige(arrastrarEnVisor([q0, q0], flags: .option) == nil, "no se pudo pulsar con ⌥")
        exige(m.motas.count == 5 && m.revelado == inicial, "⌥ y clic no descartó una propuesta: quedan \(m.motas.count)")
        // Un clic a dos píxeles de otra: esa mota, con el retoque del motor, y un paso de deshacer.
        let q1 = en(Self.motasDePrueba[1]), radio = m.tamanoRetoque / 100
        exige(arrastrarEnVisor([q1, q1]) == nil, "no se pudo pulsar en la mota")
        let una = await esperar(tope: 10) { m.retoques.count == 1 && m.motas.count == 4 } != nil
        exige(una, "tras el clic hay \(m.retoques.count) retoques y \(m.motas.count) propuestas (aviso: \(m.aviso ?? "-"))")
        await finDeEvento("clic DT085")
        let delMotor = try? m.revelador?.sesion.retocar(inicial, puntos: [CGPoint(x: q1.x / l.bounds.width, y: q1.y / l.bounds.height)], radio: radio)
        exige(delMotor != nil && m.revelado == delMotor, "el clic no dejó lo que da el motor en ese punto")
        let antes = bytes(m.editada)
        // Las demás, de una vez.
        let todas = pulsar("Quitar todas", en: w) { m.quitarMotas() }
        let limpias = await esperar(tope: 10) { m.retoques.count == 5 && m.motas.isEmpty } != nil
        exige(limpias, "tras «Quitar todas» hay \(m.retoques.count) retoques y \(m.motas.count) propuestas (aviso: \(m.aviso ?? "-"))")
        await finDeEvento("quitar DT085")
        exige(m.undoManager?.undoActionName == "Quitar 4 motas", "el paso de deshacer se llama \(m.undoManager?.undoActionName ?? "-")")
        exige(await esperar { m.editada != nil && bytes(m.editada) != antes } != nil, "quitarlas no cambió la foto")
        // Pintar: un trazo, con sus puntos; y ⌥ y clic en él lo borra.
        let trazo = stride(from: 0.0, through: 60, by: 6).map { en((x: 300 + $0, y: 680)) }
        exige(arrastrarEnVisor(trazo) == nil, "no se pudo pintar")
        let pintado = await esperar(tope: 10) { m.retoques.count == 6 && m.colaRetoque != nil } != nil
        exige(pintado && (m.retoques.last?.puntos.count ?? 0) >= 5, "pintar dejó \(m.retoques.count) retoques, el último de \(m.retoques.last?.puntos.count ?? 0) puntos")
        await finDeEvento("pintar DT085")
        await capturar("18b_retoques")
        exige(arrastrarEnVisor([trazo[5], trazo[5]], flags: .option) == nil, "no se pudo pulsar en el retoque")
        exige(await esperar(tope: 10) { m.retoques.count == 5 } != nil, "⌥ y clic no borró el retoque: hay \(m.retoques.count)")
        await finDeEvento("borrar DT085")
        // Dos clics seguidos: ninguno se pierde.
        for p in [(x: 150.0, y: 700.0), (x: 1100.0, y: 700.0)] { _ = arrastrarEnVisor([en(p), en(p)]) }
        exige(await esperar(tope: 10) { m.retoques.count == 7 } != nil, "de dos clics seguidos quedan \(m.retoques.count - 5)")
        await finDeEvento("dos clics DT085")
        let guardado = (try? BibliotecaMotor(ruta: biblioteca).documento(foto: foto.id)) ?? nil
        exige(guardado == m.documento, "los retoques no quedaron en la biblioteca")
        // Deshacer: los dos clics, el borrado, el trazo, «Quitar todas» y el primer clic.
        for _ in 0..<6 { m.undoManager?.undo() }
        exige(m.revelado == inicial, "seis deshacer no vuelven al negativo sin retocar")
        exige(await esperar(tope: 10) { m.retoques.isEmpty && m.motas.count == 5 } != nil,
              "al deshacer quedan \(m.retoques.count) retoques y \(m.motas.count) propuestas (la descartada no vuelve)")
        // El recorte la cierra, y Q la cierra.
        m.herramientaRecorte = true
        exige(!m.herramientaRetocar && self.motasLimpias(m), "abrir el recorte no cerró la de retocar")
        m.herramientaRecorte = false
        tecla("q", 12, w)
        exige(await esperar(tope: 5) { m.herramientaRetocar } != nil, "Q no volvió a abrirla")
        tecla("q", 12, w)
        exige(await esperar(tope: 5) { !m.herramientaRetocar && self.lienzo()?.retoque == nil } != nil, "Q no la cerró")
        await miniaturasAlDia("retocar_dt085", m)
        let t0 = CFAbsoluteTimeGetCurrent()
        for _ in 0..<20 { Modelo.menusAlDia() }
        let menusMs = (CFAbsoluteTimeGetCurrent() - t0) * 50
        paso("retocar_dt085", ["menus_al_dia_ms": menusMs, "buscar_por_su_boton": boton, "quitar_por_su_boton": todas, "deshacer": m.revelado == inicial])
    }

    private func motasLimpias(_ m: Modelo) -> Bool { m.motas.isEmpty && m.retoques.isEmpty && !m.motasBuscadas }
}
