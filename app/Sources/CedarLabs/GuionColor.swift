import AppKit
import CedarKit

/// Color por punto y la mezcla desde la foto (T081), por la app: el cuentagotas, las muestras, las flechas, Supr, lo que alcanza y
/// arrastrar sobre la foto. Qué color sale lo juzga el motor; aquí, que cada gesto pida lo suyo, se vea y deje un paso.
extension Guion {
    /// Seis franjas de color y una gris, de 900 × 600.
    private func escribirFranjas(_ url: URL) throws -> Bool {
        let franjas: [[UInt8]] = [[200, 60, 50], [205, 130, 45], [190, 185, 50], [55, 165, 65], [50, 75, 195], [165, 55, 175], [120, 120, 120]]
        let (w, h) = (900, 600)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        for y in 0..<h {
            for x in 0..<w { for c in 0..<3 { px[y * rep.bytesPerRow + x * 3 + c] = franjas[x * 7 / w][c] } }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    func colorT081(_ m: Modelo) async {
        guard let w = ventanaApp else { return exige(false, "color: sin ventana") }
        let url = dir.appendingPathComponent("franjas.tif")
        guard (try? escribirFranjas(url)) == true else { return exige(false, "color: sin foto") }
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == "franjas.tif" }) else { return exige(false, "color: no se importó") }
        let (desplegadas, mas, espacio) = (m.desplegadas, m.masDesplegadas, m.espacio)
        defer { (m.desplegadas, m.masDesplegadas, m.espacio, m.verAlcance) = (desplegadas, mas, espacio, false) }
        m.espacio = .darkroom
        m.desplegadas = [Modelo.seccionPuntos, Modelo.seccionMezcla]
        m.masDesplegadas = []
        await m.seleccionar(foto.id)
        exige(await esperar(tope: 5) { m.editada != nil && m.vistaPuntos?.puntos.isEmpty == true } != nil, "color: la sección no sale")
        await finDeEvento("color, abierta")
        w.makeFirstResponder(nil)
        guard let partida = m.revelado else { return }
        func en(_ k: Int) -> Double { (Double(k) + 0.5) / 7 }
        func visto(_ k: Int) -> [Int] {
            guard let img = m.editada, let d = bytes(img) else { return [0, 0, 0] }
            let i = img.height / 2 * img.bytesPerRow + Int(en(k) * Double(img.width)) * 4
            return (0..<3).map { Int(d[i + $0]) }
        }
        func gris(_ c: [Int]) -> Bool { (c.max() ?? 0) - (c.min() ?? 0) <= 2 }
        func lejos(_ a: [Int], _ b: [Int]) -> Int { zip(a, b).map { abs($0 - $1) }.max() ?? 0 }
        /// Que el último gesto sea un paso, y que deshacerlo y rehacerlo vuelvan a los documentos exactos.
        func unPaso(_ que: String, desde antes: DocumentoRevelado?, nombre: String) async {
            await finDeEvento("color, \(que)")
            let despues = m.revelado
            exige(despues != antes && undo?.undoActionName == nombre, "color, \(que): el paso es «\(undo?.undoActionName ?? "-")», y no «\(nombre)», o no cambió nada")
            undo?.undo()
            exige(m.revelado == antes, "color, \(que): un deshacer no vuelve a lo de antes")
            await finDeEvento("color, \(que), deshecho")
            undo?.redo()
            exige(m.revelado == despues, "color, \(que): rehacer no lo deja igual")
            await finDeEvento("color, \(que), rehecho")
        }
        func coger(_ k: Int, _ n: Int) async {
            m.cuentagotas = .color
            exige(await esperar(tope: 2) { self.lienzo()?.cuentagotas != nil } != nil, "color: el cuentagotas no llega al visor")
            let fallo = clicEnVisor(en(k), 0.5) { m.cuentagotas == nil || m.notaCuentagotas != nil }
            exige(await esperar(tope: 5) { m.cuentagotas == nil && m.vistaPuntos?.puntos.count == n } != nil, "color: el clic en la franja \(k) deja \(m.vistaPuntos?.puntos.count ?? -1) colores: \(fallo ?? m.notaCuentagotas ?? "-")")
        }
        let original = (0..<7).map(visto)
        await capturar("81_color_sin_ninguno")

        // Un clic coge el color, lo deja elegido con las flechas en su tono, y la foto no cambia.
        if !pulsar("Coger un color", en: w, si: { m.cuentagotas = .color }) { paso("color_boton_por_el_modelo") }
        exige(await esperar(tope: 2) { m.cuentagotas == .color && m.letreroCuentagotas?.contains("color") == true } != nil, "color: el botón no coge el cuentagotas")
        await coger(3, 1)
        exige(m.colorElegido == 0 && m.controlElegido == "pointColor.0.hueShift" && m.controlesPunto.count == 8, "color: recién cogido, el elegido es \(String(describing: m.controlElegido))")
        await unPaso("coger", desde: partida, nombre: "Coger un color")
        exige(await esperar(tope: 5) { (0..<7).allSatisfy { lejos(visto($0), original[$0]) <= 1 } } != nil, "color: cogerlo cambia la foto")
        // Las flechas lo mueven: el verde cambia, el gris y el morado no.
        m.elegirControl("pointColor.0.hueShift")
        var antes = m.revelado
        for _ in 0..<6 { tecla("\u{F703}", 124, w, [.shift]) }
        exige(await esperar(tope: 5) { lejos(visto(3), original[3]) > 15 } != nil && lejos(visto(6), original[6]) <= 1 && lejos(visto(5), original[5]) <= 1,
              "color: con las flechas, el verde pasa de \(original[3]) a \(visto(3)), y el gris queda en \(visto(6))")
        exige(m.revelado != antes && (try? m.revelado?.valor("pointColor.0.hueShift")) ?? 0 > 0, "color: ⇧→ no mueve el tono")
        await finDeEvento("color, flechas")
        exige(undo?.undoActionName == "Color 1: Tono", "color: el paso de las flechas es «\(undo?.undoActionName ?? "-")»")
        await capturar("81_color_uno")

        // Lo que alcanza: el verde como es, lo demás en gris; mientras se cambia el color, la foto; al soltar, vuelve.
        m.verAlcance = true
        exige(await esperar(tope: 5) { gris(visto(6)) && gris(visto(5)) && lejos(visto(3), original[3]) <= 2 } != nil, "color: lo que alcanza sale \((0..<7).map(visto))")
        await capturar("81_color_alcance")
        if let c = m.controlesPunto.first(where: { $0.id.hasSuffix("satShift") }) {
            antes = m.revelado
            m.previsualizar(c, enseñado: 40)
            exige(await esperar(tope: 5) { lejos(visto(5), original[5]) <= 1 } != nil && m.alcanceVisto == nil, "color: moviendo la saturación sigue en gris")
            m.confirmar(c, desde: antes.map { .proceso2($0) } ?? m.documento)
            exige(await esperar(tope: 5) { gris(visto(5)) } != nil, "color: al soltar no vuelve lo que alcanza")
            await finDeEvento("color, saturación")
        }
        if let c = m.controlesPunto.first(where: { $0.id.hasSuffix(".range") }) {
            let d = m.documento
            m.previsualizar(c, enseñado: 90)
            exige(m.alcanceVisto == 0, "color: moviendo el alcance, no se ve")
            m.confirmar(c, desde: d)
            await finDeEvento("color, alcance")
        }
        // Con el cuentagotas en la mano se ve la foto, que es de donde se coge; al soltarlo, vuelve.
        m.cuentagotas = .color
        exige(await esperar(tope: 5) { lejos(visto(5), original[5]) <= 1 } != nil, "color: con el cuentagotas en la mano, la foto sigue en gris")
        m.cuentagotas = nil
        exige(await esperar(tope: 5) { gris(visto(5)) } != nil, "color: al soltar el cuentagotas no vuelve lo que alcanza")
        m.verAlcance = false
        exige(await esperar(tope: 5) { lejos(visto(5), original[5]) <= 1 } != nil, "color: al apagarlo no vuelve la foto")

        // Un segundo; elegir el primero conserva el deslizador, y Supr quita el elegido.
        await coger(0, 2)
        exige(m.colorElegido == 1, "color: el segundo no queda elegido")
        m.elegirColor(0)
        exige(m.controlElegido == "pointColor.0.hueShift" && m.controlesPunto.first?.id == "pointColor.0.hueShift", "color: al cambiar de color, las flechas van a \(m.controlElegido ?? "-")")
        await capturar("81_color_dos")
        await finDeEvento("color, antes de Supr")
        antes = m.revelado
        tecla("\u{7F}", 51, w)
        exige(m.vistaPuntos?.puntos.count == 1 && m.colorElegido == 0 && m.controlElegido == nil, "color: Supr deja \(m.vistaPuntos?.puntos.count ?? -1)")
        await unPaso("Supr", desde: antes, nombre: "Quitar un color")
        m.quitarColor()
        await finDeEvento("color, el último")
        exige(m.vistaPuntos?.puntos.isEmpty == true && m.revelado == partida, "color: quitarlos todos no deja la foto como estaba")
        // Esc suelta el cuentagotas, y cerrar la sección también.
        m.cuentagotas = .color
        tecla("\u{1b}", 53, w)
        exige(m.cuentagotas == nil, "color: Esc no lo suelta")
        m.cuentagotas = .color
        m.desplegadas.remove(Modelo.seccionPuntos)
        exige(m.cuentagotas == nil && m.vistaPuntos == nil, "color: cerrar la sección lo deja en la mano")
        m.desplegadas.insert(Modelo.seccionPuntos)

        await mezclaDesdeLaFoto(m, w, partida, original, visto, en)

        // En blanco y negro no actúan, y se dice.
        await coger(3, 1)
        if let r = m.revelado, let bn = try? r.conBlancoYNegro(true) {
            m.confirmar(.proceso2(bn), desde: m.documento, nombre: "Blanco y negro")
            await finDeEvento("color, blanco y negro")
            exige(m.motivoSinCoger?.contains("blanco y negro") == true && m.controlesPunto.allSatisfy { !m.activo($0) }, "color: en blanco y negro no dice por qué: \(m.motivoSinCoger ?? "-")")
            await capturar("81_color_bn")
        }
        m.confirmar(.proceso2(partida), desde: m.documento, nombre: "Partida")
        await finDeEvento("color, partida")
        exige(m.revelado == partida && m.aviso == nil, "color: al acabar no queda como empezó, o hay un aviso: \(m.aviso ?? "-")")
        await miniaturasAlDia("color", m, solo: [foto.id])
        paso("color_t081")
    }

    private func mezclaDesdeLaFoto(_ m: Modelo, _ w: NSWindow, _ partida: DocumentoRevelado, _ original: [[Int]], _ visto: (Int) -> [Int], _ en: (Int) -> Double) async {
        if !pulsar("Saturación", en: w, si: { m.ajusteEnFoto = .color(.saturacion) }) { paso("mezcla_boton_por_el_modelo") }
        exige(await esperar(tope: 2) { m.ajusteEnFoto == .color(.saturacion) && self.lienzo()?.tono != nil } != nil, "mezcla: la herramienta no se coge")
        guard let l = lienzo() else { return exige(false, "mezcla: sin lienzo") }
        let a = Double(l.enclosingScrollView?.magnification ?? 1)
        func arrastra(_ k: Int, _ dy: Double, flags: NSEvent.ModifierFlags = []) -> String? {
            let p = CGPoint(x: en(k) * l.bounds.width, y: 0.5 * l.bounds.height)
            return arrastrarEnVisor([p, CGPoint(x: p.x, y: p.y - dy / 2 / a), CGPoint(x: p.x, y: p.y - dy / a)], flags: flags, porLaApp: true)
        }
        // Un clic sin arrastrar, nada. 60 puntos hacia abajo, 30 menos de la banda del verde; el gris y el morado, igual.
        if let e = arrastra(3, 0) { exige(false, "mezcla: \(e)") }
        _ = await esperar(tope: 3) { m.gestoEnFoto == nil }
        exige(m.revelado == partida, "mezcla: un clic sin arrastrar cambia algo")
        if let e = arrastra(3, -60) { exige(false, "mezcla: \(e)") }
        exige(await esperar(tope: 5) { m.gestoEnFoto == nil && m.revelado != partida } != nil, "mezcla: el arrastre no deja nada")
        let verde = (try? m.revelado?.valor("mixer.green.sat")) ?? 0
        exige(abs(verde + 30) < 0.6 && m.bandasEnFoto.isEmpty, "mezcla: arrastrar 60 hacia abajo deja el verde en \(verde)")
        await finDeEvento("mezcla, arrastre")
        exige(undo?.undoActionName == "Saturación desde la foto", "mezcla: el paso es «\(undo?.undoActionName ?? "-")»")
        exige(await esperar(tope: 5) { zip(visto(3), original[3]).contains { abs($0 - $1) > 6 } && visto(6) == original[6] } != nil, "mezcla: el verde pasa de \(original[3]) a \(visto(3))")
        await capturar("81_mezcla_desde_la_foto")
        undo?.undo()
        exige(m.revelado == partida, "mezcla: un deshacer no vuelve a lo de antes")
        await finDeEvento("mezcla, deshecho")
        // Con ⌥, la décima parte; y a medio arrastre se ve qué se mueve.
        if let e = arrastra(3, 60, flags: .option) { exige(false, "mezcla, ⌥: \(e)") }
        _ = await esperar(tope: 5) { m.gestoEnFoto == nil && m.revelado != partida }
        let fino = (try? m.revelado?.valor("mixer.green.sat")) ?? 0
        exige(abs(fino - 3) < 0.6, "mezcla: con ⌥ deja \(fino)")
        await finDeEvento("mezcla, ⌥")
        undo?.undo()
        await finDeEvento("mezcla, ⌥ deshecho")
        m.empezarEnFoto(x: en(3), y: 0.5)
        m.moverEnFoto(40, fino: false)
        exige(await esperar(tope: 5) { m.letreroEnFoto?.contains("Verde") == true } != nil, "mezcla: a medio arrastre dice «\(m.letreroEnFoto ?? "-")»")
        await capturar("81_mezcla_a_medias")
        m.moverEnFoto(-40, fino: false)
        m.terminarEnFoto()
        await finDeEvento("mezcla, ida y vuelta")
        exige(m.revelado == partida, "mezcla: volver a donde empezó no deja la foto como estaba")
        // Sobre el gris, lo dice sobre la foto y sigue en la mano; Esc la suelta.
        if let e = arrastra(6, 40) { exige(false, "mezcla, gris: \(e)") }
        exige(await esperar(tope: 5) { m.notaEnFoto?.contains("gris") == true } != nil && m.revelado == partida && m.ajusteEnFoto != nil && m.aviso == nil, "mezcla: sobre un gris dice «\(m.letreroEnFoto ?? "-")»")
        tecla("\u{1b}", 53, w)
        exige(m.ajusteEnFoto == nil, "mezcla: Esc no la suelta")
        m.ajusteEnFoto = .color(.tono)
        m.desplegadas.remove(Modelo.seccionMezcla)
        exige(m.ajusteEnFoto == nil, "mezcla: cerrar la sección la deja en la mano")
        m.desplegadas.insert(Modelo.seccionMezcla)
        // En blanco y negro, lo clara que sale cada banda.
        if let bn = try? partida.conBlancoYNegro(true) {
            m.ajusteEnFoto = .color(.saturacion)
            m.desplegadas.insert(Modelo.seccionMezclaBn)
            m.confirmar(.proceso2(bn), desde: m.documento, nombre: "Blanco y negro")
            await finDeEvento("mezcla, blanco y negro")
            exige(m.ajusteEnFoto == nil && m.arrastresOfrecidos == [.luminancia], "mezcla: en blanco y negro ofrece \(m.arrastresOfrecidos)")
            m.ajusteEnFoto = .color(.luminancia)
            _ = await esperar(tope: 2) { self.lienzo()?.tono != nil }
            if let e = arrastra(3, 60) { exige(false, "mezcla, blanco y negro: \(e)") }
            _ = await esperar(tope: 5) { m.gestoEnFoto == nil && m.revelado != bn }
            let v = (try? m.revelado?.valor("bw.green")) ?? 0
            exige(abs(v - 30) < 0.6, "mezcla: en blanco y negro deja el verde en \(v)")
            await finDeEvento("mezcla, blanco y negro, arrastre")
            await capturar("81_mezcla_bn")
        }
        m.ajusteEnFoto = nil
        m.confirmar(.proceso2(partida), desde: m.documento, nombre: "Partida")
        await finDeEvento("mezcla, partida")
    }
}
