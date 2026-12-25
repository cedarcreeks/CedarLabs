import AppKit
import CedarKit

/// «Auto» y el cuentagotas del balance (T079, A8), por la app: las teclas, los botones, el menú, cuánto se aplica y el deshacer.
extension Guion {
    /// Una rampa de grises con una dominante y un cuadro quemado en el centro. En 8 bits, como un JPEG de cámara.
    private func escribirDominante(_ url: URL, _ luz: [Double]) throws -> Bool {
        let (w, h) = (900, 600)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        for y in 0..<h {
            for x in 0..<w {
                let quemado = (380..<520).contains(x) && (230..<370).contains(y)
                let g = 0.12 + 0.45 * Double(x) / Double(w)
                for c in 0..<3 { px[y * rep.bytesPerRow + x * 3 + c] = quemado ? 255 : UInt8(255 * g * luz[c]) }
            }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    func automaticoT079(_ m: Modelo) async {
        guard let w = ventanaApp else { return exige(false, "automático: sin ventana") }
        let urls = ["naranja.tif", "azul.tif"].map { dir.appendingPathComponent($0) }
        do {
            guard try escribirDominante(urls[0], [1.12, 1, 0.80]), try escribirDominante(urls[1], [0.85, 1, 1.18]) else { return exige(false, "automático: sin fotos") }
        } catch { return exige(false, "automático: \(error)") }
        await m.importar(urls)
        guard let una = m.fotos.first(where: { $0.nombre == "naranja.tif" }), let otra = m.fotos.first(where: { $0.nombre == "azul.tif" }),
              let s = try? SesionMotor(ruta: una.path) else { return exige(false, "automático: no se importaron") }
        let doc = { (id: Int64) -> Documento? in try? m.documentoDe(id) }
        let (desplegadas, espacio) = (m.desplegadas, m.espacio)
        defer { (m.desplegadas, m.espacio) = (desplegadas, espacio) }
        m.espacio = .darkroom
        m.desplegadas = ["luz", "color"]
        await m.seleccionar(una.id)
        exige(await esperar(tope: 5) { m.editada != nil && m.revelado != nil } != nil, "automático: la foto no se abrió en 0.2")
        await finDeEvento("automático, abierta")
        guard let partida = m.revelado else { return }
        var hechos: [String: Any] = [:]

        // La W lo coge, el visor lo sabe y dice qué pulsar.
        w.makeFirstResponder(nil)
        tecla("w", 13, w)
        exige(await esperar(tope: 2) { m.cuentagotas == .balance && self.lienzo()?.cuentagotas != nil } != nil, "automático: W no coge el cuentagotas del balance")
        exige(m.letreroCuentagotas?.contains("gris") == true, "automático: el visor no dice qué pulsar: \(m.letreroCuentagotas ?? "-")")
        // En lo quemado: lo dice sobre la foto, no cambia nada y sigue en la mano.
        let paso0 = m.undoManager?.undoActionName
        var fallo = clicEnVisor(0.5, 0.5) { m.notaCuentagotas != nil || m.cuentagotas == nil }
        _ = await esperar(tope: 5) { m.notaCuentagotas != nil || m.cuentagotas == nil }
        exige(m.notaCuentagotas?.contains("quemada") == true && m.cuentagotas == .balance && m.revelado == partida && m.undoManager?.undoActionName == paso0,
              "automático: en lo quemado, nota «\(m.notaCuentagotas ?? "-")», en la mano \(String(describing: m.cuentagotas)), clic \(fallo ?? "sí")")
        exige(m.aviso == nil, "automático: abrió un aviso: \(m.aviso ?? "")")
        await capturar("79_cuentagotas_quemado")
        // Esc lo suelta, y la nota se va con él.
        tecla("\u{1b}", 53, w)
        exige(m.cuentagotas == nil && m.letreroCuentagotas == nil, "automático: Esc no suelta el cuentagotas")
        await finDeEvento("automático, Esc")

        // En un gris: el documento del motor en ese punto, un paso de deshacer, y se suelta.
        tecla("w", 13, w)
        _ = await esperar(tope: 2) { self.lienzo()?.cuentagotas != nil }
        fallo = clicEnVisor(0.2, 0.7) { m.revelado != partida }
        exige(await esperar(tope: 5) { m.revelado != partida } != nil, "automático: el clic en un gris no cambió nada (\(fallo ?? "se pulsó"), nota \(m.notaCuentagotas ?? "-"))")
        let elegido = try? s.elegirBalance(partida, x: 0.2, y: 0.7).documento
        exige(elegido != nil && m.revelado == elegido && m.cuentagotas == nil, "automático: el balance del clic no es el que da el motor ahí")
        exige(m.undoManager?.undoActionName == "Balance con el cuentagotas", "automático: el paso es «\(m.undoManager?.undoActionName ?? "-")»")
        m.elegirControl(Modelo.idBalance, traer: true)
        exige(await esperar(tope: 3) { self.leido(w.contentView).contains { $0.texto.contains("Cuánto se aplica") } } != nil, "automático: no sale cuánto se aplica")
        await capturar("79_balance")

        // Cuánto se aplica, con las flechas: un paso de deshacer por pulsación, y un clic en «Quitar» lo deja como estaba.
        exige(m.ajustablesVisibles.contains(Modelo.idBalance), "automático: la cantidad no está entre los controles de las flechas")
        m.elegirControl(Modelo.idBalance)
        await finDeEvento("automático, antes de la flecha")
        tecla("\u{F702}", 123, w, [.shift])
        await finDeEvento("automático, flecha")
        let parte = elegido.flatMap { try? $0.conBalance(parcial: 0.9, desde: partida) }
        exige(m.balanceVigente?.cantidad == 90 && m.revelado == parte, "automático: ⇧← deja el \(m.balanceVigente.map { "\($0.cantidad)" } ?? "-") %")
        m.elegirControl(nil)
        m.undoManager?.undo()
        exige(m.revelado == elegido && doc(una.id) == elegido.map(Documento.proceso2), "automático: deshacer la cantidad no vuelve al 100 %")
        await finDeEvento("automático, deshacer la cantidad")
        hechos["quitar_con_el_boton"] = pulsar("Quitar", en: w) { m.balanceOriginal() }
        exige(m.revelado == partida && m.balanceVigente == nil, "automático: «Quitar» no vuelve al balance de la foto")
        await finDeEvento("automático, quitar")

        // Las herramientas se quitan unas a otras.
        tecla("w", 13, w)
        await finDeEvento("automático, W")
        m.herramientaRecorte = true
        exige(m.cuentagotas == nil, "automático: el recorte deja el cuentagotas en la mano")
        await finDeEvento("automático, recorte")
        tecla("w", 13, w)
        await finDeEvento("automático, W con el recorte")
        exige(m.cuentagotas == .balance && !m.herramientaRecorte, "automático: W no cierra el recorte")
        tecla("w", 13, w)
        exige(m.cuentagotas == nil, "automático: la segunda W no lo suelta")
        await finDeEvento("automático, W fuera")

        // ⇧A: lo mismo que el motor, en un paso.
        tecla("A", 0, w, [.shift])
        let luz = try? s.automatico(.luz, en: partida)
        exige(await esperar(tope: 5) { m.revelado == luz } != nil && luz != partida, "automático: ⇧A no pone la luz que da el motor")
        exige(m.undoManager?.undoActionName == "Auto", "automático: el paso de ⇧A es «\(m.undoManager?.undoActionName ?? "-")»")
        await capturar("79_auto_luz")
        m.undoManager?.undo()
        exige(m.revelado == partida, "automático: deshacer ⇧A")
        await finDeEvento("automático, deshacer la luz")

        // ⌥⇧A: la luz y el balance, en un paso; y cuánto del balance se aplica, sin tocar la luz (T100).
        tecla("A", 0, w, [.shift, .option])
        let todo = try? s.automatico(.luzYBalance, en: partida)
        exige(await esperar(tope: 5) { m.revelado == todo } != nil && todo != partida && todo != luz, "automático: ⌥⇧A no pone la luz y el balance que da el motor")
        exige(m.undoManager?.undoActionName == "Luz y balance automáticos", "automático: el paso de ⌥⇧A es «\(m.undoManager?.undoActionName ?? "-")»")
        exige(m.balanceVigente != nil, "automático: tras ⌥⇧A no se ofrece cuánto del balance")
        m.elegirControl("light.contrast", traer: true)
        exige(await esperar(tope: 3) { self.leido(w.contentView).contains { $0.texto.contains("Auto con el balance") } } != nil, "automático: el botón «Auto con el balance» no se lee entero")
        await capturar("100_luz_y_balance")
        m.elegirControl(nil)
        await finDeEvento("automático, antes de la cantidad")
        let antesDeLaCantidad = m.documento
        m.previsualizarBalance(0)
        m.confirmarBalance(desde: antesDeLaCantidad)
        exige(m.revelado?.balanceOriginal == true && m.revelado == todo.flatMap { try? $0.conBalance(parcial: 0, desde: partida) } && m.revelado != partida,
              "automático: con el balance al 0 % no queda la luz sola")
        for _ in 0..<2 { m.undoManager?.undo() }
        exige(m.revelado == partida, "automático: deshacer ⌥⇧A")
        await finDeEvento("automático, deshacer la luz y el balance")

        // En Studio, a las dos elegidas por el menú: cada una con su medida, y un solo paso.
        let antes = [doc(una.id), doc(otra.id)]
        m.espacio = .studio
        m.elegidas = [una.id, otra.id]
        await finDeEvento("automático, Studio")
        let ruta = ["Edición", "Balance automático en las 2 elegidas"]
        _ = await esperar(tope: 3) { self.activaEnMenus(ruta) == true }
        exige(elegirEnMenus(ruta), "automático: «\(ruta[1])» no está en el menú o está apagado")
        exige(await esperar(tope: 20) { m.medidaEnLote == nil && m.ultimaMedidaEnLote?.tarea == .automatico(.balance) } != nil, "automático: el lote no acabó")
        let suyos = [una, otra].map { f -> Documento? in
            guard case let .proceso2(r)? = antes[f.id == una.id ? 0 : 1] else { return nil }
            return (try? SesionMotor(ruta: f.path).automatico(.balance, en: r)).map(Documento.proceso2)
        }
        exige(suyos[0] != suyos[1] && [doc(una.id), doc(otra.id)] == suyos, "automático: el lote no deja en cada una lo que da el motor")
        exige(m.aviso == nil && m.documento == suyos[0], "automático: tras el lote, aviso «\(m.aviso ?? "-")»")
        await miniaturasAlDia("automático en varias", m, solo: [una.id, otra.id])
        m.undoManager?.undo()
        exige([doc(una.id), doc(otra.id)] == antes, "automático: un deshacer no devuelve las dos")
        await finDeEvento("automático, deshacer el lote")

        // En un negativo color, «Auto» apagado y la W coge el punto gris.
        m.espacio = .darkroom
        m.elegidas = [una.id]
        await finDeEvento("automático, Darkroom")
        if let n = try? s.medirNegativo(try partida.conMaterial("negative_colour")) {
            m.confirmar(.proceso2(n), desde: m.documento, nombre: "Material")
            await finDeEvento("automático, negativo")
            exige(!m.puedeAutomatico(.luz) && activaEnMenus(["Edición", "Luz automática"]) == false, "automático: se ofrece la luz en un negativo")
            tecla("w", 13, w)
            exige(await esperar(tope: 2) { m.cuentagotas == .gris } != nil, "automático: en un negativo color, W coge \(String(describing: m.cuentagotas))")
            await capturar("79_negativo")
            m.cuentagotas = nil
            m.undoManager?.undo()
            await finDeEvento("automático, fuera el negativo")
        } else { exige(false, "automático: no se pudo medir el negativo de prueba") }
        exige(m.revelado == partida, "automático: al acabar no queda como empezó")
        await miniaturasAlDia("automático", m, solo: [una.id, otra.id])
        paso("automatico_t079", hechos)
    }
}
