import AppKit
import CedarKit

/// Lo que se ve en vez de la foto (T088): los deslizadores con ⌥ y las motas en blanco. Se juzga contra lo que da el motor para ese
/// documento y ese tamaño, y contra la foto de antes al soltar.
extension Guion {
    func vistasT088(_ m: Modelo) async {
        await conCopias(m, [("vistas.jpg", "srgb_q90.jpg")]) { _ in await vistas(m) }
    }

    private func vistas(_ m: Modelo) async {
        guard let w = ventanaApp, let f = m.fotos.first(where: { $0.nombre == "vistas.jpg" }) else { return exige(false, "vistas: sin ventana, o no se importa la foto") }
        if m.seleccion != f.id { await m.seleccionar(f.id) }
        m.espacio = .darkroom
        if m.revelado == nil { m.pasarARevelado02() }
        m.zoom(.ajustar)
        func quieta() async -> Bool {
            await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && m.documentoVisto == m.documento && m.loDeEncima == m.ultimoEncima } != nil
        }
        guard await quieta() else { return exige(false, "vistas: la foto no se abre") }
        let porId = Dictionary(uniqueKeysWithValues: m.secciones.flatMap(\.controles).map { ($0.id, $0) })
        let opcionDeVerdad = m.opcionPulsada
        defer { (m.opcionPulsada, m.verMotas, m.herramientaRetocar) = (opcionDeVerdad, false, false) }

        /// Lo que da el motor para el documento de ahora, al tamaño de la última vista.
        func delMotor(_ que: Revelador.LoDeEncima) -> Data? {
            guard let r = m.revelado, let s = m.sesionMotor else { return nil }
            switch que {
            case let .control(id): return bytes(try? s.revelarControl(r, control: id, ladoMayor: m.ultimoLado, paraPantalla: true))
            case let .motas(n): return bytes(try? s.revelarMotas(r, sensibilidad: n, ladoMayor: m.ultimoLado, paraPantalla: true))
            default: return nil
            }
        }
        func seVe(_ que: Revelador.LoDeEncima, _ cuando: String) async {
            let llego = await esperar(tope: 5) { m.ultimoEncima == que && m.documentoVisto == m.documento && self.bytes(m.editada) == delMotor(que) } != nil
            exige(llego, "vistas, \(cuando): no se ve \(que) (se pidió \(String(describing: m.ultimoEncima)), lado \(m.ultimoLado))")
        }

        // (V1) ⌥ a mitad de un arrastre, sin mover el ratón; soltarla, volverla a pulsar, y soltar el deslizador con ella puesta.
        for (id, v, letrero) in [("light.exposure", 1.2, "Lo que se quema"), ("light.blacks", -80.0, "Lo que se pierde en negro")] {
            guard let c = porId[id] else { exige(false, "vistas: no hay «\(id)»"); continue }
            m.opcionPulsada = { false }
            let partida = m.documento, pasos = m.undoManager?.canUndo ?? false
            m.previsualizar(c, enseñado: v)
            exige(await quieta() && m.controlMirado == nil, "vistas, \(id): sin ⌥ ya enseña otra cosa")
            let foto = bytes(m.editada)
            m.opcionPulsada = { true }
            await seVe(.control(id), "\(id), ⌥ a mitad")
            exige(m.letreroVista == letrero, "vistas, \(id): dice «\(m.letreroVista ?? "-")»")
            await capturar("88_vista_\(id.replacingOccurrences(of: ".", with: "_"))")
            m.previsualizar(c, enseñado: v * 0.9)
            await seVe(.control(id), "\(id), moviéndolo")
            m.previsualizar(c, enseñado: v)
            await seVe(.control(id), "\(id), de vuelta")
            m.opcionPulsada = { false }
            exige(await esperar(tope: 5) { m.ultimoEncima == nil && self.bytes(m.editada) == foto } != nil, "vistas, \(id): al soltar ⌥ no vuelve la foto")
            m.opcionPulsada = { true }
            await seVe(.control(id), "\(id), ⌥ otra vez")
            m.confirmar(c, desde: partida)
            exige(await quieta() && m.controlMirado == nil && m.ultimoEncima == nil && m.relojOpcion == nil,
                  "vistas, \(id): al soltar el deslizador con ⌥ sigue la vista")
            exige(m.undoManager?.undoActionName == c.nombre, "vistas, \(id): el paso se llama \(m.undoManager?.undoActionName ?? "-")")
            await finDeEvento("T088 \(id)")
            m.undoManager?.undo()
            await finDeEvento("T088 \(id), deshacer")
            exige(m.documento == partida && (m.undoManager?.canUndo ?? false) == pasos, "vistas, \(id): no fue un solo paso de deshacer")
            _ = await quieta()
        }
        // Uno sin vista propia, con ⌥: la foto.
        if let c = porId["light.contrast"] {
            let partida = m.documento
            m.previsualizar(c, enseñado: 20)
            exige(await quieta() && m.controlMirado == nil && m.ultimoEncima == nil, "vistas: el contraste con ⌥ enseña otra cosa")
            m.confirmar(c, desde: partida)
            await finDeEvento("T088, contraste")
            m.undoManager?.undo()
            await finDeEvento("T088, contraste, deshacer")
        }
        m.opcionPulsada = { false }
        _ = await quieta()

        // (V2) Las motas, por la tecla; la herramienta sigue sirviendo, y al cerrarla vuelve la foto.
        let foto = bytes(m.editada), sinTocar = m.documento
        opcionDeMenu("Quitar motas y retocar")?.isEnabled = false
        tecla("q", 12, w)
        exige(await esperar(tope: 5) { m.herramientaRetocar } != nil, "vistas: Q no abre la de retocar")
        await finDeEvento("T088, retocar")
        tecla("a", 0, w)
        exige(await esperar(tope: 5) { m.verMotas } != nil, "vistas: A no enseña las motas")
        await seVe(.motas(50), "motas")
        exige(m.letreroVista == "Motas en blanco", "vistas, motas: dice «\(m.letreroVista ?? "-")»")
        m.sensibilidadVistaMotas = 90
        await seVe(.motas(90), "motas, con más sensibilidad")
        await capturar("88_vista_motas")
        if let l = lienzo() {
            let p = CGPoint(x: 0.4 * l.bounds.width, y: 0.4 * l.bounds.height)
            exige(arrastrarEnVisor([p, p]) == nil, "vistas: no se pudo pulsar en la foto")
            exige(await esperar(tope: 10) { m.retoques.count == 1 } != nil, "vistas: con las motas a la vista no se retoca")
            await seVe(.motas(90), "motas, tras retocar")
            await finDeEvento("T088, retoque")
            m.undoManager?.undo()
            exige(await esperar(tope: 10) { m.retoques.isEmpty && m.documento == sinTocar } != nil, "vistas: deshacer no quita el retoque")
        }
        tecla("q", 12, w)
        exige(await esperar(tope: 5) { !m.herramientaRetocar && m.ultimoEncima == nil && self.bytes(m.editada) == foto } != nil,
              "vistas: al cerrar la herramienta no vuelve la foto")
        m.verMotas = false

        // Un paso de arrastre con la vista no cuesta mucho más que sin ella (V1: 25 %): intercalados, la mediana de cada uno.
        var ms: [Bool: [Double]] = [:]
        if let c = porId["light.exposure"] {
            let partida = m.documento
            for i in 0..<60 {
                let con = i % 2 == 1
                m.opcionPulsada = { con }
                m.previsualizar(c, enseñado: 0.5 + Double(i) / 100)
                _ = await esperar(tope: 5) { m.documentoVisto == m.documento }
                if i >= 10, let s = m.ultimoMotor { ms[con, default: []].append(s * 1000) }
            }
            m.opcionPulsada = { false }
            m.confirmar(c, desde: partida)
            await finDeEvento("T088, tiempos")
            m.undoManager?.undo()
            _ = await quieta()
        }
        let mediana = { (v: [Double]) in v.sorted()[v.count / 2] }
        if let sin = ms[false].map(mediana), let con = ms[true].map(mediana) {
            paso("vistas_t088", ["paso_ms": sin, "paso_con_vista_ms": con])
        }
    }
}
