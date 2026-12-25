import AppKit
import CedarKit

/// T069, M3: las máscaras con el ratón, sobre una foto recortada, enderezada y con perspectiva. El criterio, en
/// `docs/PENDIENTES.md`: lo que se dibuja queda a un píxel de la vista como mucho de donde se arrastró, y se ve en rojo. Que las
/// asas están donde el revelado pone la máscara lo juzga el motor (`tests/mascaras_manos.rs`).
extension Guion {
    func manosT069(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil && m.revelado != nil && !m.secciones.isEmpty }
        guard let w = ventanaApp, let i = m.info, m.revelado != nil else { exige(false, "T069, manos: sin ventana o sin revelado de 0.2"); return }
        var r: [String: Any] = [:]
        func anota(_ clave: String, _ bien: Bool, _ detalle: @autoclosure () -> String) {
            r[clave] = bien
            exige(bien, "T069, manos, \(clave): \(detalle())")
        }
        let (desplegadas, partida) = (m.desplegadas, m.documento)
        m.elegirControl(nil)
        m.verAntes = false
        m.comparar = false
        m.ordenRecorte("crop.straighten", ["angle": 5], nombre: "T069, ángulo")
        if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "geometry.vertical" }), let d = m.revelado {
            m.previsualizar(c, enseñado: 30)
            m.confirmar(c, desde: .proceso2(d))
        } else { exige(false, "T069, manos: sin el control de la perspectiva vertical") }
        m.desplegadas = [Modelo.seccionMascaras]
        m.zoom(.ajustar)
        await finDeEvento("T069, encuadre")
        _ = await esperar(tope: 5) { m.editada != nil && (self.lienzo()?.bounds.width ?? 0) > 0 }
        try? await Task.sleep(for: .milliseconds(500))
        guard let l = lienzo() else { exige(false, "T069, manos: sin lienzo"); return }
        let encuadrada = m.documento
        /// Un punto de la vista (0–1) en el lienzo, y lo lejos que están dos en píxeles de la vista.
        func en(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x * l.bounds.width, y: y * l.bounds.height) }
        func px(_ a: CGPoint?, _ p: CGPoint) -> Double {
            guard let a, let img = m.editada else { return .infinity }
            return hypot((a.x - p.x / l.bounds.width) * Double(img.width), (a.y - p.y / l.bounds.height) * Double(img.height))
        }
        func asa(_ n: Int, _ id: Int64? = nil) -> CGPoint? { m.vistaMascaras.first { $0.id == id ?? m.mascaraElegida }?.partes.first?.asa(n) }
        func lugar(_ n: Int) -> CGPoint { asa(n).map { en($0.x, $0.y) } ?? .zero }
        func tramo(_ a: CGPoint, _ b: CGPoint) -> [CGPoint] { (0...4).map { CGPoint(x: a.x + (b.x - a.x) * CGFloat($0) / 4, y: a.y + (b.y - a.y) * CGFloat($0) / 4) } }
        func raton(_ tipo: NSEvent.EventType, _ p: CGPoint) {
            if let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                          windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) {
                if tipo == .mouseMoved { l.mouseMoved(with: e) } else { w.sendEvent(e) }
            }
        }
        /// Un arrastre, y que sea un solo paso de deshacer con su nombre.
        func arrastra(_ clave: String, _ a: CGPoint, _ b: CGPoint, _ flags: NSEvent.ModifierFlags = [], nombre: String) async {
            if let e = arrastrarEnVisor(tramo(a, b), flags: flags) { exige(false, "T069, manos, \(clave): \(e)") }
            await finDeEvento("T069, \(clave)")
            anota("\(clave)_paso", undo?.undoActionName == nombre && m.gestoMascara == nil, "«\(undo?.undoActionName ?? "-")», no «\(nombre)»")
        }
        /// Cuánto rojo de más hay en un punto de la vista respecto a la foto sin máscara, en niveles.
        func rojo(_ p: CGPoint, _ foto: Data) -> Int {
            guard let img = m.editada, let d = bytes(img) else { return 0 }
            let (x, y) = (Int(p.x / l.bounds.width * Double(img.width)), Int(p.y / l.bounds.height * Double(img.height)))
            let k = min(max(y, 0), img.height - 1) * img.bytesPerRow + min(max(x, 0), img.width - 1) * 4
            // la vista va en un orden de bytes u otro: se mira cuánto cambia el píxel entero
            return (0..<4).map { abs(Int(d[k + $0]) - Int(foto[k + $0])) }.max() ?? 0
        }
        guard let foto = bytes(await m.revelarAparte(encuadrada)) else { exige(false, "T069, manos: sin la foto de partida"); return }

        // Preparar la herramienta y dejarla con Esc: nada cambia.
        m.dibujarMascara("linear")
        anota("cruz", await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true } != nil, "el visor no está para dibujar")
        raton(.mouseMoved, en(0.5, 0.5))
        anota("cursor_dibujar", NSCursor.current == .crosshair, "el cursor no es la cruz")
        try? await Task.sleep(for: .milliseconds(200))
        await capturar("11_mascara_dibujar")
        tecla("\u{1b}", 53, w)
        anota("esc", await esperar(tope: 4) { m.dibujandoMascara == nil } != nil && m.documento == encuadrada, "Esc no la dejó, o cambió algo")

        // Un lineal: de donde se pulsa a donde se suelta, y en rojo.
        m.dibujarMascara("linear")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        let (a, b) = (en(0.3, 0.3), en(0.5, 0.62))
        await arrastra("lineal", a, b, nombre: "Añadir máscara")
        anota("lineal", px(asa(1), a) <= 1 && px(asa(2), b) <= 1 && m.mascaras.count == 1 && m.dibujandoMascara == nil,
              "principio a \(px(asa(1), a)) px y final a \(px(asa(2), b)) px, \(m.mascaras.count) máscaras")
        let (fuerte, nada) = (en(0.25, 0.2), en(0.6, 0.8))
        anota("rojo", await esperar(tope: 5) { rojo(fuerte, foto) > 30 && rojo(nada, foto) <= 1 } != nil, "rojo \(rojo(fuerte, foto)) donde llega y \(rojo(nada, foto)) donde no")
        anota("rojo_sin_tocar_la_foto", bytes(await m.revelarAparte(m.documento)) == foto, "la foto cambió con una máscara a cero")
        await capturar("11_mascara_rojo")
        raton(.mouseMoved, lugar(0))
        anota("cursor_mover", NSCursor.current == .openHand, "sobre el centro, el cursor no es la mano")

        // Su final, y toda ella por el centro.
        let c = en(0.7, 0.55)
        await arrastra("final", lugar(2), c, nombre: "Estirar la máscara")
        anota("final", px(asa(2), c) <= 1 && px(asa(1), a) <= 1, "final a \(px(asa(2), c)) px, principio a \(px(asa(1), a)) px")
        let d = en(0.45, 0.5)
        await arrastra("mover", lugar(0), d, nombre: "Mover la máscara")
        anota("mover", px(asa(0), d) <= 1, "centro a \(px(asa(0), d)) px")
        let lineal = m.mascaraElegida

        // Un radial con ⇧, un círculo; estirarlo por un lado y girarlo.
        m.dibujarMascara("radial")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        let (centro, esquina) = (en(0.62, 0.4), en(0.75, 0.6))
        let deUno = { (p: CGPoint) in CGPoint(x: p.x / l.bounds.width, y: p.y / l.bounds.height) }
        /// Dónde quedan los lados derecho e inferior del radial, con ⇧ y sin ella, según el motor.
        let lados = [true, false].map { con -> [CGPoint] in
            guard let d = try? m.revelado?.arrastrandoMascara(.dibujar(clase: "radial", nombre: "R"), desde: deUno(centro), hasta: deUno(esquina), mayusculas: con,
                                                              elegida: nil, ancho: i.width, alto: i.height).documento,
                  let p = try? d.vistaMascaras(ancho: i.width, alto: i.height).last?.partes.first else { return [] }
            return [p.asa(1), p.asa(2)].compactMap { $0.map { en($0.x, $0.y) } }
        }
        await arrastra("radial", centro, esquina, .shift, nombre: "Añadir máscara")
        anota("radial", px(asa(0), centro) <= 1 && m.mascaras.count == 2 && m.mascaraElegida != lineal, "centro a \(px(asa(0), centro)) px, \(m.mascaras.count) máscaras")
        let falta = zip([asa(1), asa(2)], lados[0]).map { px($0, $1) }
        anota("radial_mayusculas", falta.count == 2 && falta.allSatisfy { $0 <= 1 } && zip([asa(1), asa(2)], lados[1]).contains { px($0, $1) > 3 },
              "los lados, a \(falta) px del círculo; sin ⇧ serían \(lados[1])")
        let lado = lugar(1), mas = CGPoint(x: centro.x + (lado.x - centro.x) * 1.5, y: centro.y + (lado.y - centro.y) * 1.5)
        await arrastra("tamano", lado, mas, nombre: "Cambiar el tamaño de la máscara")
        anota("tamano", px(asa(1), mas) <= 1 && px(asa(0), centro) <= 1, "lado a \(px(asa(1), mas)) px, centro a \(px(asa(0), centro)) px")
        let gira = en(0.66, 0.75)
        await arrastra("girar", lugar(5), gira, nombre: "Girar la máscara")
        let (u, v) = (CGVector(dx: lugar(1).x - centro.x, dy: lugar(1).y - centro.y), CGVector(dx: gira.x - centro.x, dy: gira.y - centro.y))
        let desvio = abs(atan2(u.dx * v.dy - u.dy * v.dx, u.dx * v.dx + u.dy * v.dy))
        anota("girar", desvio < 0.003, "el lado se desvía \(desvio * 180 / .pi)° del puntero")
        await capturar("11_mascara_radial")

        // Esc a mitad de un dibujo: la que se estaba dibujando desaparece, se vuelve a la elegida de antes y soltar no hace nada.
        let (sinDibujar, elegidaAntes, pasoAntes) = (m.documento, m.mascaraElegida, undo?.undoActionName)
        m.dibujarMascara("linear")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        raton(.leftMouseDown, en(0.2, 0.2))
        raton(.leftMouseDragged, en(0.4, 0.4))
        let naciendo = m.mascaras.count == 3
        tecla("\u{1b}", 53, w)
        let vuelve = await esperar(tope: 4) { m.dibujandoMascara == nil && m.documento == sinDibujar } != nil
        raton(.leftMouseDragged, en(0.5, 0.5))
        raton(.leftMouseUp, en(0.5, 0.5))
        await finDeEvento("T069, Esc a mitad")
        anota("esc_a_mitad", naciendo && vuelve && m.documento == sinDibujar && m.mascaraElegida == elegidaAntes && undo?.undoActionName == pasoAntes,
              "naciendo \(naciendo), vuelve \(vuelve), \(m.mascaras.count) máscaras, elegida \(String(describing: m.mascaraElegida)), «\(undo?.undoActionName ?? "-")»")

        // Un clic en el centro de la otra la elige, sin cambiar nada ni dejar un paso.
        let (antesDelClic, paso0) = (m.documento, undo?.undoActionName)
        if let p = asa(0, lineal).map({ en($0.x, $0.y) }) {
            // con el pulso de una mano: 2 px de pantalla no son un arrastre
            let temblor = CGPoint(x: p.x + 2 / (l.enclosingScrollView?.magnification ?? 1), y: p.y)
            raton(.leftMouseDown, p)
            raton(.leftMouseDragged, temblor)
            raton(.leftMouseUp, temblor)
        }
        anota("clic", await esperar(tope: 4) { m.mascaraElegida == lineal } != nil && m.documento == antesDelClic && undo?.undoActionName == paso0,
              "elegida \(String(describing: m.mascaraElegida)), «\(undo?.undoActionName ?? "-")»")

        // Con un ajuste se ve la foto; O la pone en rojo y la quita; mover el deslizador también lo quita.
        if let x = m.controlesMascara.first(where: { $0.id == "mascara.exposure" }) {
            let antes = m.documento
            m.previsualizar(x, enseñado: 1)
            let sinRojo = m.mascaraEnRojo == nil && l.mascaras != nil
            m.confirmar(x, desde: antes)
            await finDeEvento("T069, ajuste")
            anota("con_ajuste", sinRojo && m.mascaraEnRojo == nil, "con un ajuste sigue en rojo")
            let conEfecto = bytes(await m.revelarAparte(m.documento))
            _ = await esperar(tope: 5) { self.bytes(m.editada) == conEfecto }
            tecla("o", 31, w)
            anota("tecla_o", await esperar(tope: 5) { m.verMascara && m.mascaraEnRojo == lineal && conEfecto.map { rojo(fuerte, $0) > 20 } == true } != nil,
                  "O no la puso en rojo: \(m.verMascara), \(String(describing: m.mascaraEnRojo))")
            let conUno = m.documento
            m.previsualizar(x, enseñado: 1.5)
            let mirando = m.mascaraEnRojo == nil
            m.confirmar(x, desde: conUno)
            await finDeEvento("T069, otro ajuste")
            anota("al_mover_no", mirando && m.mascaraEnRojo == lineal, "moviendo el deslizador, el rojo \(mirando ? "no vuelve" : "tapa el efecto")")
            tecla("o", 31, w)
            anota("tecla_o_otra_vez", await esperar(tope: 5) { !m.verMascara && m.mascaraEnRojo == nil } != nil, "O no lo quitó")
        }

        // Intro la pone en el centro; con el recorte abierto no se cogen; y todo se deshace.
        m.dibujarMascara("radial")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        tecla("\r", 36, w)
        anota("intro", await esperar(tope: 4) { m.mascaras.count == 3 && m.dibujandoMascara == nil } != nil, "\(m.mascaras.count) máscaras")
        m.herramientaRecorte = true
        anota("con_el_recorte", await esperar(tope: 4) { l.mascaras == nil && l.recorte != nil } != nil && m.mascaraEnRojo == nil, "siguen sobre la foto con el recorte abierto")
        m.herramientaRecorte = false
        _ = await esperar(tope: 4) { l.mascaras != nil }
        m.desplegadas = []
        anota("seccion_cerrada", await esperar(tope: 4) { l.mascaras == nil && m.mascaraEnRojo == nil } != nil, "siguen sobre la foto con la sección cerrada")
        var pasos = 0
        while m.documento != encuadrada, pasos < 30, undo?.canUndo == true {
            undo?.undo()
            pasos += 1
            await finDeEvento("T069, deshacer \(pasos)")
        }
        r["pasos"] = pasos
        // tres dibujadas o puestas, cuatro arrastres y dos ajustes
        anota("deshacer", m.documento == encuadrada && pasos == 9, "\(pasos) pasos hasta el documento de antes: \(m.documento == encuadrada)")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        m.desplegadas = desplegadas
        m.elegirMascara(nil)
        await finDeEvento("T069, manos, fin")
        r["foto"] = "\(i.width) × \(i.height)"
        paso("manos_t069", r)
    }

    /// La fluidez de un arrastre sobre la foto con la de 12 MP (T069; el umbral y la medida, los de A8): mover una máscara que se ve
    /// en rojo, mover una con ajustes, y lo mismo con tres máscaras, cada una con los suyos.
    func fluidezManosT069(_ m: Modelo) async {
        guard let url = grande else { exige(false, "T069, fluidez: el guion no recibió la foto de 12 MP (--grande)"); return }
        if !m.fotos.contains(where: { $0.nombre == url.lastPathComponent }) { await m.importar([url]) }
        guard let foto = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else { exige(false, "T069, fluidez: no se importó la foto"); return }
        m.espacio = .darkroom
        (m.comparar, m.verAntes, m.marcaRecorte, m.herramientaRecorte, m.herramientaRetocar) = (false, false, false, false, false)
        if m.seleccion != foto.id { await m.seleccionar(foto.id) }
        if m.revelado == nil { m.pasarARevelado02() }
        guard await esperar(tope: 10, { m.revelado != nil && m.editada != nil && !m.secciones.isEmpty }) != nil, let w = ventanaApp
        else { exige(false, "T069, fluidez: la foto de 12 MP no llegó en 0.2"); return }
        let (desplegadas, partida) = (m.desplegadas, m.documento)
        let marco = await aPantallaCompleta(m)
        m.desplegadas = [Modelo.seccionMascaras]
        var filas: [String: Any] = ["geometria": geometriaVisor()], lentos: [String] = []
        func mide(_ caso: String) async {
            guard let l = lienzo(), let e = m.mascaraElegida, let p = m.vistaMascaras.first(where: { $0.id == e })?.partes.first?.asa(0)
            else { exige(false, "T069, fluidez, \(caso): sin el centro que arrastrar"); return }
            func raton(_ tipo: NSEvent.EventType, _ q: CGPoint) {
                if let e = NSEvent.mouseEvent(with: tipo, location: l.convert(q, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                              windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) { w.sendEvent(e) }
            }
            let a = CGPoint(x: p.x * l.bounds.width, y: p.y * l.bounds.height), paso = l.bounds.width / 200
            try? await Task.sleep(for: .milliseconds(500))
            var (lat, mot, entero): ([Double], [Double], [Double]) = ([], [], [])
            raton(.leftMouseDown, a)
            for k in 1...30 {
                let (antes, t) = (m.editada, Date())
                raton(.leftMouseDragged, CGPoint(x: a.x + CGFloat(k) * paso, y: a.y + CGFloat(k) * paso / 2))
                guard await esperar(tope: 3, { m.editada !== antes }) != nil, let x = m.ultimaLatencia, let y = m.ultimoMotor else { break }
                lat.append(x * 1000); mot.append(y * 1000); entero.append(Date().timeIntervalSince(t) * 1000)
            }
            raton(.leftMouseUp, CGPoint(x: a.x + 30 * paso, y: a.y + 15 * paso))
            await finDeEvento("T069, fluidez, \(caso)")
            exige(lat.count == 30, "T069, fluidez, \(caso): sólo \(lat.count) de 30 vistas")
            guard lat.count == 30 else { return }
            (lat, mot, entero) = (lat.sorted(), mot.sorted(), entero.sorted())
            let d = { (x: Double) in (x * 10).rounded() / 10 }
            filas[caso] = ["mediana": d(lat[15]), "p95": d(lat[28]), "peor": d(lat[29]), "motor_mediana": d(mot[15]), "motor_p95": d(mot[28]),
                           "raton_a_vista_p95": d(entero[28]), "lado": m.ultimoLado, "por": m.ultimaVistaPor]
            if lat[28] > Guion.topeA8 * 1000 { lentos.append("\(caso) \(d(lat[28])) ms") }
        }
        m.anadirMascara("radial")
        await finDeEvento("T069, fluidez, radial")
        await mide("en_rojo")
        func ajusta(_ v: [String: Double]) { m.ordenMascara("mask.adjust", ["values": v], nombre: "T069") }
        ajusta(["exposure": 0.8, "contrast": 20])
        await mide("con_ajustes")
        m.anadirMascara("linear")
        ajusta(["exposure": -0.7, "saturation": 20, "temp": 15])
        m.anadirMascara("radial")
        ajusta(["clarity": 30, "shadows": 25, "exposure": 0.3])
        await finDeEvento("T069, fluidez, tres")
        await mide("tres_con_ajustes")
        exige(lentos.isEmpty, "T069, fluidez: pasan de 33 ms por paso: \(lentos.joined(separator: ", "))")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        m.desplegadas = desplegadas
        if let marco { w.setFrame(marco, display: true) }
        await finDeEvento("T069, fluidez, fin")
        paso("fluidez_manos_t069", filas)
    }
}
