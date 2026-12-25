import AppKit
import CedarKit

/// T069, M4: el pincel de las máscaras con el ratón, sobre una foto enderezada. El criterio, en `docs/PENDIENTES.md`. Que lo pintado
/// cae bajo el círculo lo juzga el motor (`tests/mascaras_manos.rs`); aquí, que la app le manda los puntos y las teclas que son.
extension Guion {
    func pincelT069(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil && m.revelado != nil && !m.secciones.isEmpty }
        guard let w = ventanaApp, m.revelado != nil else { exige(false, "T069, pincel: sin ventana o sin revelado de 0.2"); return }
        var r: [String: Any] = [:]
        func anota(_ clave: String, _ bien: Bool, _ detalle: @autoclosure () -> String) {
            r[clave] = bien
            exige(bien, "T069, pincel, \(clave): \(detalle())")
        }
        let (desplegadas, partida, pincel) = (m.desplegadas, m.documento, m.pincel)
        m.elegirControl(nil)
        (m.verAntes, m.comparar) = (false, false)
        m.pincel = Pincel()
        m.ordenRecorte("crop.straighten", ["angle": 5], nombre: "T069, ángulo")
        m.desplegadas = [Modelo.seccionMascaras]
        m.zoom(.ajustar)
        await finDeEvento("T069, pincel, encuadre")
        _ = await esperar(tope: 5) { m.editada != nil && (self.lienzo()?.bounds.width ?? 0) > 0 }
        try? await Task.sleep(for: .milliseconds(500))
        guard let l = lienzo() else { exige(false, "T069, pincel: sin lienzo"); return }
        let encuadrada = m.documento
        guard let foto = bytes(await m.revelarAparte(encuadrada)) else { exige(false, "T069, pincel: sin la foto de partida"); return }
        func en(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x * l.bounds.width, y: y * l.bounds.height) }
        func linea(_ a: CGPoint, _ b: CGPoint, _ n: Int = 12) -> [CGPoint] {
            (0...n).map { CGPoint(x: a.x + (b.x - a.x) * CGFloat($0) / CGFloat(n), y: a.y + (b.y - a.y) * CGFloat($0) / CGFloat(n)) }
        }
        func raton(_ tipo: NSEvent.EventType, _ p: CGPoint, _ flags: NSEvent.ModifierFlags = []) {
            if let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                                          windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) {
                if tipo == .mouseMoved { l.mouseMoved(with: e) } else { w.sendEvent(e) }
            }
        }
        /// Cuánto cambia un punto de la vista respecto a la foto sin máscara, en niveles.
        func rojo(_ p: CGPoint) -> Int {
            guard let img = m.editada, let d = bytes(img), d.count == foto.count else { return -1 }
            let (x, y) = (Int(p.x / l.bounds.width * Double(img.width)), Int(p.y / l.bounds.height * Double(img.height)))
            let k = min(max(y, 0), img.height - 1) * img.bytesPerRow + min(max(x, 0), img.width - 1) * 4
            return (0..<4).map { abs(Int(d[k + $0]) - Int(foto[k + $0])) }.max() ?? 0
        }
        func pinta(_ clave: String, _ puntos: [CGPoint], _ flags: NSEvent.ModifierFlags = [], porLaApp: Bool = false, nombre: String) async {
            if let e = arrastrarEnVisor(puntos, flags: flags, porLaApp: porLaApp) { exige(false, "T069, pincel, \(clave): \(e)") }
            await finDeEvento("T069, pincel, \(clave)")
            anota("\(clave)_paso", undo?.undoActionName == nombre && m.gestoMascara == nil, "«\(undo?.undoActionName ?? "-")», no «\(nombre)»")
        }

        // Cogerlo: el círculo está en medio de lo que se ve hasta que llega el puntero, y luego va con él.
        m.dibujarMascara(Modelo.clasePincel)
        anota("circulo", await esperar(tope: 4) { l.mascaras?.pincel != nil } != nil && l.punteroPincel == nil, "sin círculo, o ya con el puntero")
        let (a, b) = (en(0.3, 0.3), en(0.6, 0.35))
        raton(.mouseMoved, a)
        anota("sigue_al_puntero", l.punteroPincel.map { hypot($0.x - a.x, $0.y - a.y) < 0.01 } == true && NSCursor.current == .crosshair,
              "el círculo en \(String(describing: l.punteroPincel)), no en \(a)")
        let ancho = (l.mascaras?.pincel?.radio ?? 0) * l.bounds.width

        // Un trazo: una máscara nueva, en rojo bajo él y nada fuera del círculo. Grande y sin difuminar: con el borde suave, o con un
        // círculo de 5 px, no se nota que el círculo se quede corto.
        (m.pincel.valores[Pincel.prefijo + "borde"], m.pincel.valores[Pincel.prefijo + "tamano"]) = (0, 64)
        _ = await esperar(tope: 4) { (l.mascaras?.pincel?.radio ?? 0) * l.bounds.width > ancho * 3 }
        let duro = (l.mascaras?.pincel?.radio ?? 0) * l.bounds.width
        await pinta("trazo", linea(a, b), nombre: "Añadir máscara")
        m.pincel = Pincel()
        // a un lado y a otro del borde del círculo que enseña el cursor, en perpendicular al trazo
        let medio = en(0.45, 0.325), largo = hypot(b.x - a.x, b.y - a.y)
        let aLado = { (k: CGFloat) in CGPoint(x: medio.x - (b.y - a.y) / largo * duro * k, y: medio.y + (b.x - a.x) / largo * duro * k) }
        let (dentro, lejos) = (aLado(0.93), aLado(1.07))
        anota("trazo", m.mascaras.count == 1 && m.mascara?.nombre == "Pincel 1" && m.pintando, "\(m.mascaras.map(\.nombre)), con el pincel \(m.pintando)")
        anota("rojo", await esperar(tope: 5) { rojo(medio) > 20 && rojo(dentro) > 20 && rojo(lejos) == 0 } != nil,
              "\(rojo(medio)) en el trazo, \(rojo(dentro)) a 0,93 radios y \(rojo(lejos)) a 1,07, con el círculo de \(duro) px")
        await capturar("11_mascara_pincel")
        let id = m.mascaraElegida

        // Otro trazo va a la misma; ⌥ quita; ⇧ y un clic siguen en recta.
        await pinta("otro", linea(en(0.3, 0.6), en(0.5, 0.6)), nombre: "Pintar en la máscara")
        anota("otro", m.mascaras.count == 1 && m.mascaraElegida == id && m.mascara?.partes.count == 1, "\(m.mascaras.count) máscaras")
        _ = await esperar(tope: 5) { rojo(en(0.4, 0.6)) > 20 }
        let antesDeQuitar = rojo(medio)
        await pinta("quitar", linea(en(0.4, 0.325), en(0.5, 0.325)), .option, nombre: "Borrar con el pincel")
        anota("quitar", await esperar(tope: 5) { (0..<antesDeQuitar / 2).contains(rojo(medio)) } != nil, "de \(antesDeQuitar) a \(rojo(medio))")
        let (final, camino) = (en(0.7, 0.8), en(0.6, 0.6 + 0.2 * 1.0 / 2))
        await pinta("punto", [en(0.5, 0.6), en(0.5, 0.6)], nombre: "Pintar en la máscara")
        _ = await esperar(tope: 5) { rojo(en(0.5, 0.6)) > 20 }
        let sinRecta = rojo(camino)
        await pinta("recta", [final, final], .shift, nombre: "Pintar en la máscara")
        anota("recta", await esperar(tope: 5) { rojo(camino) > 20 } != nil && sinRecta == 0, "de \(sinRecta) a \(rojo(camino)) a mitad de la recta")

        // El tamaño, con las flechas y los corchetes: es del pincel, no de la foto, y pintar no lo suelta.
        let (sinTocar, pasoAntes, tam) = (m.documento, undo?.undoActionName, Pincel.prefijo + "tamano")
        m.elegirControl(tam)
        tecla("\u{f703}", 124, w)
        tecla("\u{f703}", 124, w, .shift)
        let masAncho = await esperar(tope: 4) { (l.mascaras?.pincel?.radio ?? 0) * l.bounds.width > ancho * 1.5 } != nil
        anota("flechas", m.pincel.valor("tamano") == 27 && m.celda(Pincel.controles[0]).valor == 27 && masAncho, "tamaño \(m.pincel.valor("tamano")), círculo \(masAncho)")
        tecla("[", 33, w)
        anota("corchetes", m.pincel.valor("tamano") == 24, "tamaño \(m.pincel.valor("tamano"))")
        anota("no_es_de_la_foto", m.documento == sinTocar && undo?.undoActionName == pasoAntes, "cambió la foto, o dejó un paso")
        m.pincel.borra = true
        await pinta("borrar", linea(en(0.3, 0.6), en(0.4, 0.6)), porLaApp: true, nombre: "Borrar con el pincel")
        anota("sigue_elegido", m.controlElegido == tam, "pintar soltó el tamaño: \(m.controlElegido ?? "-")")
        m.pincel.borra = false
        m.elegirControl(nil)

        // Esc a mitad de un trazo: como si no se hubiera empezado.
        let antesDeEsc = m.documento
        raton(.leftMouseDown, en(0.8, 0.3))
        raton(.leftMouseDragged, en(0.85, 0.4))
        let naciendo = m.documento != antesDeEsc
        tecla("\u{1b}", 53, w)
        raton(.leftMouseDragged, en(0.9, 0.5))
        raton(.leftMouseUp, en(0.9, 0.5))
        await finDeEvento("T069, pincel, Esc")
        anota("esc", naciendo && m.documento == antesDeEsc && !m.pintando && m.mascaraElegida == id, "naciendo \(naciendo), igual \(m.documento == antesDeEsc), pincel \(m.pintando)")

        // Coger el pincel para otra y soltarlo sin pintar: vuelve la que estaba. Con «Pintar», va a la elegida; Intro lo suelta.
        m.dibujarMascara(Modelo.clasePincel)
        let sinElegir = m.mascaraElegida == nil
        tecla("\r", 36, w)
        anota("soltar_sin_pintar", await esperar(tope: 4) { !m.pintando && m.mascaraElegida == id } != nil && sinElegir && m.mascaras.count == 1,
              "elegida \(String(describing: m.mascaraElegida)), \(m.mascaras.count) máscaras")
        m.dibujarMascara(Modelo.clasePincel, enLaElegida: true)
        _ = await esperar(tope: 4) { l.mascaras?.pincel != nil }
        // Con ajustes, mientras se pinta se ve su efecto y no el rojo.
        m.ordenMascara("mask.adjust", ["values": ["exposure": 1.5]], nombre: "T069, ajuste")
        await finDeEvento("T069, pincel, ajuste")
        raton(.leftMouseDown, en(0.8, 0.2))
        raton(.leftMouseDragged, en(0.85, 0.25))
        let sinRojo = m.mascaraEnRojo == nil && m.mascaras.count == 1
        raton(.leftMouseUp, en(0.85, 0.25))
        await finDeEvento("T069, pincel, con ajuste")
        let revelada = bytes(await m.revelarAparte(m.documento))
        anota("con_ajustes", sinRojo && revelada != foto, "rojo con ajustes, o la foto no cambia")
        anota("vista_entera", await esperar(tope: 5) { self.bytes(m.editada) == revelada } != nil, "tras soltar, la vista no es la del revelado a tamaño completo")
        m.dibujarMascara(nil)

        // Restarle un lineal, y quitar el pincel: el lineal pasa a ser el principio, y suma.
        m.dibujarMascara("linear", op: "subtract")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true && l.mascaras?.pincel == nil }
        await pinta("restar", linea(en(0.3, 0.2), en(0.6, 0.5), 4), nombre: "Restar de la máscara")
        anota("restar", m.mascaras.count == 1 && m.mascara?.partes.map(\.operacion) == ["add", "subtract"] && !m.pintando, "\(m.mascara?.partes.map(\.operacion) ?? [])")
        await capturar("11_mascara_partes")
        if let x = m.mascara { m.quitarParte(x, 0) }
        await finDeEvento("T069, pincel, quitar parte")
        anota("quitar_parte", m.mascara?.partes.map { "\($0.clase) \($0.operacion)" } == ["linear add"], "\(m.mascara?.partes.map { "\($0.clase) \($0.operacion)" } ?? [])")

        // Sumarle otro pincel: el primer trazo pone la parte, y el segundo va a ella.
        m.dibujarMascara(Modelo.clasePincel, op: "add")
        _ = await esperar(tope: 4) { l.mascaras?.pincel != nil }
        await pinta("sumar", linea(en(0.2, 0.7), en(0.3, 0.7), 4), nombre: "Sumar a la máscara")
        await pinta("sumar_mas", linea(en(0.2, 0.8), en(0.3, 0.8), 4), nombre: "Pintar en la máscara")
        anota("sumar", m.mascaras.count == 1 && m.mascara?.partes.map(\.clase) == ["linear", "brush"], "\(m.mascara?.partes.map(\.clase) ?? [])")
        m.dibujarMascara(nil)

        var pasos = 0
        while m.documento != encuadrada, pasos < 30, undo?.canUndo == true {
            undo?.undo()
            pasos += 1
            await finDeEvento("T069, pincel, deshacer \(pasos)")
        }
        r["pasos"] = pasos
        // siete trazos, un ajuste, una parte puesta y otra quitada, y dos trazos más
        anota("deshacer", m.documento == encuadrada && pasos == 12, "\(pasos) pasos hasta el documento de antes: \(m.documento == encuadrada)")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        (m.desplegadas, m.pincel) = (desplegadas, pincel)
        m.elegirMascara(nil)
        await finDeEvento("T069, pincel, fin")
        paso("pincel_t069", r)
    }

    /// El criterio P4 y el C3 de lo pintado que se guarda (T071): con la foto de 12 MP y diez o treinta trazos ya puestos, los últimos 60
    /// pasos de uno de 300 puntos, en rojo y con ajustes, y después 30 de «Exposición» con todo lo pintado.
    func fluidezPincelT069(_ m: Modelo) async {
        guard let url = grande, let foto = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else { exige(false, "T069, pincel, fluidez: sin la foto de 12 MP"); return }
        m.espacio = .darkroom
        (m.comparar, m.verAntes, m.marcaRecorte, m.herramientaRecorte, m.herramientaRetocar) = (false, false, false, false, false)
        if m.seleccion != foto.id { await m.seleccionar(foto.id) }
        guard await esperar(tope: 10, { m.revelado != nil && m.editada != nil && !m.secciones.isEmpty }) != nil, let w = ventanaApp, let i = m.info
        else { exige(false, "T069, pincel, fluidez: la foto de 12 MP no llegó en 0.2"); return }
        let (desplegadas, partida, pincel) = (m.desplegadas, m.documento, m.pincel)
        let marco = await aPantallaCompleta(m)
        m.pincel = Pincel()
        m.desplegadas = [Modelo.seccionMascaras]
        var filas: [String: Any] = [:], lentos: [String] = []
        func resume(_ caso: String, _ lat: [Double], _ mot: [Double], de n: Int, escala: Double, lado: Any) -> Bool {
            exige(lat.count == n, "T069, pincel, fluidez, \(caso): sólo \(lat.count) de \(n) vistas")
            guard lat.count == n else { return false }
            let (lat, mot) = (lat.sorted(), mot.sorted())
            let d = { (x: Double) in (x * 10).rounded() / 10 }, p95 = Int((Double(n) * 0.95).rounded(.up)) - 1
            filas[caso] = ["mediana": d(lat[n / 2]), "p95": d(lat[p95]), "peor": d(lat[n - 1]), "motor_mediana": d(mot[n / 2]), "motor_p95": d(mot[p95]), "escala": escala,
                           "lado": lado, "por": m.ultimaVistaPor]
            if lat[p95] > Guion.topeA8 * 1000 { lentos.append("\(caso) \(d(lat[p95])) ms") }
            return true
        }
        for cuantos in [10, 30] {
            let onda = { (k: Int, t: Double) in CGPoint(x: 0.05 + 0.9 * t, y: 0.1 + 0.7 * Double(k) / Double(cuantos) + 0.05 * sin(t * 25)) }
            m.confirmar(partida, desde: m.documento, nombre: "T069")
            await finDeEvento("T069, pincel, sin trazos")
            do {
                var (d, id): (DocumentoRevelado?, Int64?) = (m.revelado, nil)
                for k in 0..<cuantos {
                    guard let antes = d else { break }
                    (d, id) = try antes.pintandoMascara((0..<300).map { onda(k, Double($0) / 299) }, con: m.pincel, borra: false, nombre: "Pincel 1", elegida: id,
                                                        ancho: i.width, alto: i.height)
                }
                if let d { m.confirmar(.proceso2(d), desde: m.documento, nombre: "T069") }
                m.elegirMascara(id)
            } catch { exige(false, "T069, pincel, fluidez: \(error)") }
            await finDeEvento("T069, pincel, \(cuantos) trazos")
            for caso in ["en_rojo", "con_ajustes"] {
                if caso == "con_ajustes" { m.ordenMascara("mask.adjust", ["values": ["exposure": 0.8, "clarity": 30]], nombre: "T069") }
                m.dibujarMascara(Modelo.clasePincel, enLaElegida: true)
                _ = await esperar(tope: 4) { self.lienzo()?.mascaras?.pincel != nil }
                try? await Task.sleep(for: .milliseconds(500))
                guard let l = lienzo() else { exige(false, "T069, pincel, fluidez: sin lienzo"); return }
                func raton(_ tipo: NSEvent.EventType, _ n: Int) {
                    let q = onda(cuantos, Double(n) / 299)
                    if let e = NSEvent.mouseEvent(with: tipo, location: l.convert(CGPoint(x: q.x * l.bounds.width, y: q.y * l.bounds.height), to: nil), modifierFlags: [],
                                                  timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber, context: nil, eventNumber: 0,
                                                  clickCount: 1, pressure: tipo == .leftMouseUp ? 0 : 1) { w.sendEvent(e) }
                }
                var (lat, mot): ([Double], [Double]) = ([], [])
                raton(.leftMouseDown, 0)
                for n in 1..<300 {
                    let antes = m.editada
                    raton(.leftMouseDragged, n)
                    // los primeros, seguidos como los manda la mano; se espera a la vista en los últimos, que son los que se miden
                    if n < 230 { if n % 10 == 0 { try? await Task.sleep(for: .milliseconds(16)) }; continue }
                    guard await esperar(tope: 3, { m.editada !== antes }) != nil, let x = m.ultimaLatencia, let y = m.ultimoMotor else { break }
                    if n >= 240 { lat.append(x * 1000); mot.append(y * 1000) }
                }
                let (escala, lado) = (Double(m.ultimaEscala), m.ultimoLado)
                raton(.leftMouseUp, 299)
                await finDeEvento("T069, pincel, fluidez, \(caso)_\(cuantos)")
                guard resume("\(caso)_\(cuantos)", lat, mot, de: 60, escala: escala, lado: lado) else { return }
                m.dibujarMascara(nil)
            }
            guard let c = m.controlesMascara.first(where: { $0.id == "mascara.exposure" }) else { exige(false, "T069, pincel, fluidez: sin «Exposición»"); return }
            try? await Task.sleep(for: .milliseconds(500))
            var (lat, mot): ([Double], [Double]) = ([], [])
            let antesDelDocumento = m.documento
            for n in 0..<34 {
                let antes = m.editada
                m.previsualizar(c, enseñado: 0.05 + Double(n) * 0.05)
                guard await esperar(tope: 3, { m.editada !== antes }) != nil, let x = m.ultimaLatencia, let y = m.ultimoMotor else { break }
                if n >= 4 { lat.append(x * 1000); mot.append(y * 1000) }
            }
            let (escala, lado) = (Double(m.ultimaEscala), m.ultimoLado)
            m.confirmar(c, desde: antesDelDocumento)
            await finDeEvento("T069, pincel, fluidez, exposicion_\(cuantos)")
            guard resume("exposicion_\(cuantos)", lat, mot, de: 30, escala: escala, lado: lado) else { return }
        }
        exige(lentos.isEmpty, "T069, pincel, fluidez: pasan de 33 ms por paso: \(lentos.joined(separator: ", "))")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        (m.desplegadas, m.pincel) = (desplegadas, pincel)
        m.elegirMascara(nil)
        if let marco { w.setFrame(marco, display: true) }
        await finDeEvento("T069, pincel, fluidez, fin")
        paso("fluidez_pincel_t069", filas)
    }
}
