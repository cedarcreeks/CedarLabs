import AppKit
import CedarKit
import Foundation

/// La fluidez del revelado de 0.2 en la app (I13.6, A8: cada deslizador a p95 ≤ 33 ms con 12 MP), aparte de `Guion.swift`
/// (T031). Mide como la persona lo sufre: cada deslizador del inspector, arrastrado por su camino de siempre
/// (`previsualizar(_:enseñado:)`), sobre la foto de 12 MP del banco del motor; la latencia es la que apunta el propio modelo,
/// desde que el deslizador cambia el documento hasta que la imagen nueva está en el modelo (`ultimaLatencia`), sin el sondeo
/// del guion.
extension Guion {
    /// El umbral de A8, escrito antes de medir (spec, aceptación de 0.2).
    static let topeA8 = 0.033

    /// La mediana en milisegundos con una cifra decimal; −1 si no hay medidas.
    static func mediana(_ v: [Double]) -> Double {
        guard !v.isEmpty else { return -1 }
        return (v.sorted()[v.count / 2] * 10_000).rounded() / 10
    }

    /// La mediana del motor en 10 pasos de exposición: el mismo testigo antes y después de recorrer los deslizadores, para
    /// separar lo que cuesta un control de un cambio de estado de la máquina (I13.6).
    func testigoA8(_ m: Modelo, _ base: Documento) async -> Double {
        guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { return -1 }
        var mot: [Double] = []
        for i in 1...10 {
            let antes = m.editada
            m.previsualizar(c, enseñado: Double(i) * 0.1)
            guard await esperar(tope: 3, { m.editada !== antes }) != nil, let e = m.ultimoMotor else { break }
            mot.append(e)
        }
        m.acabarArrastre()
        let antes = m.editada
        m.previsualizar(base)
        _ = await esperar(tope: 3) { m.editada !== antes }
        mot.sort()
        return mot.isEmpty ? -1 : (mot[mot.count / 2] * 10_000).rounded() / 10
    }

    /// La ventana de la app ocupando la zona visible de su pantalla, con la foto ajustada (T038): A8 y T037 miden como se usa
    /// la app, no en el tamaño con que se abra la ventana; los borradores de un arrastre van al tamaño dibujado. Devuelve el
    /// marco de antes, para dejarla como estaba.
    func aPantallaCompleta(_ m: Modelo) async -> NSRect? {
        guard let w = ventanaApp, let s = w.screen ?? NSScreen.main else { return nil }
        let antes = w.frame
        w.setFrame(s.visibleFrame, display: true)
        m.zoom(.ajustar)
        // el aumento de ajuste se aplica en la siguiente vuelta del bucle principal
        try? await Task.sleep(for: .milliseconds(400))
        return antes
    }

    /// La geometría del visor en píxeles físicos (T038): la ventana (puntos), el lienzo del visor y el lado mayor de la foto
    /// tal como se dibuja.
    func geometriaVisor() -> [String: Any] {
        guard let w = ventanaApp, let l = lienzo(), let sv = l.enclosingScrollView else { return ["sin_visor": true] }
        let e = w.backingScaleFactor
        let dib = max(l.frame.width, l.frame.height) * sv.magnification * e
        return ["ventana_pt": [Int(w.frame.width), Int(w.frame.height)],
                "lienzo_px": [Int((sv.frame.width * e).rounded()), Int((sv.frame.height * e).rounded())],
                "dibujado_px": Int(dib.rounded()), "aumento": (sv.magnification * 1000).rounded() / 1000, "escala_pantalla": e]
    }

    /// Lo que se dibuja ahora mismo, sin redondear, en píxeles físicos: el lado mayor de la foto, el del lienzo, y el de la foto
    /// en sus propios píxeles (que cambia con el recorte y con la óptica).
    func dibujoAhora() -> (dibujado: Double, lienzo: Double, nativo: Int)? {
        guard let w = ventanaApp, let l = lienzo(), let sv = l.enclosingScrollView else { return nil }
        let e = w.backingScaleFactor
        let foto = max(l.frame.width, l.frame.height) * e
        return (Double(foto * sv.magnification), Double(max(sv.frame.width, sv.frame.height) * e), Int(foto.rounded()))
    }

    /// A8 (§35): cada deslizador del revelado, a p95 ≤ 33 ms con 12 MP. Entró observando el 20-dic (F1) y exige desde el 22-dic
    /// (F5), con la foto compuesta por la GPU (DT066): si uno se pasa, el guion falla y dice cuál y en qué paso.
    func fluidezA8(_ m: Modelo) async {
        guard let url = grande else {
            exige(false, "A8: el guion no recibió la foto de 12 MP (--grande)")
            return
        }
        let t0 = Date()
        m.espacio = .darkroom
        m.comparar = false
        m.verAntes = false
        m.marcaRecorte = false
        m.herramientaRecorte = false
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else {
            exige(false, "A8: no se importó \(url.lastPathComponent)")
            return
        }
        await m.seleccionar(foto.id)
        _ = await esperar(tope: 10) { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        guard await esperar(tope: 10, { m.revelado != nil && m.editada != nil && !m.secciones.isEmpty }) != nil,
              let info = m.info
        else {
            exige(false, "A8: la foto de 12 MP no llegó en 0.2 (revelado \(m.revelado != nil), secciones \(m.secciones.count))")
            return
        }
        exige(info.width * info.height >= 12_000_000, "A8: la foto no es de 12 MP: \(info.width) × \(info.height)")
        let marcoPrevio = await aPantallaCompleta(m)
        let geometria = geometriaVisor()
        let base = m.documento
        let testigoInicio = await testigoA8(m, base)
        let latido = Latido()
        latido.empezar()
        MedidaHilo.empezar()
        var lentosMotor: [String] = []
        // T036: los pasos con más espera del hilo principal, con su instante desde que arrancó el proceso.
        var esperas: [(ms: Double, quien: String)] = []
        let arranque = ProcessInfo.processInfo.systemUptime
        // Con CEDAR_MUESTREO=1, la pila del hilo principal cada milisegundo, para ver qué hay en un parón (scripts/paron.py).
        let muestreo = MuestreoHilo.pedido ? MuestreoHilo() : nil
        var pasosMuestreo: [[String: Any]] = []
        muestreo?.empezar()
        var cuerposPorPaso: [Int] = [], inspectorPorPaso: [Int] = []
        var menusPorPaso: [Int] = [], contenidoPorPaso: [Int] = [], seccionesPorPaso: [Int] = []
        var filas: [[String: Any]] = []
        var fuera: [String] = []
        var todas: [Double] = []
        var visibles: [String: Bool] = [:]
        // T038: los pasos cuyo borrador no fue del lado que da la regla de Lightcraft con la geometría medida en AppKit (no la
        // que lleva el modelo).
        let dibujado = Double(geometria["dibujado_px"] as? Int ?? 0)
        let lienzo = Double((geometria["lienzo_px"] as? [Int])?.max() ?? 0)
        var fueraDeRegla: [String] = []
        for s in m.secciones {
            visibles[s.id] = NSApp.windows.contains { $0.isVisible && $0.occlusionState.contains(.visible) }
            Guion.traza("A8: sección \(s.id)")
            for c in s.controles {
                let hasta = c.max != c.defecto ? c.max : c.min
                var lat: [Double] = [], mot: [Double] = [], espAntes: [Double] = [], espDespues: [Double] = []
                var etapas: [String] = []
                // Revelados que acabaron entre una vista y la anterior (1 = sólo ella; más, el motor reveló otra cosa a la vez).
                var revelados: [Int] = [], lados: [Int] = []
                var previos = m.ultimosRevelados
                // Los pasos que fueron un borrador pequeño (0,6 del tamaño: I13.6, F4, `EscalaArrastre`).
                var pequenos = 0
                for i in 1...10 {
                    let cuerpos0 = MedidaVistas.cuerposDeslizador, inspector0 = MedidaVistas.cuerposInspector
                    let menus0 = MedidaVistas.menus, contenido0 = MedidaVistas.contenidoInspector
                    let secciones0 = MedidaVistas.secciones
                    let antes = m.editada
                    m.previsualizar(c, enseñado: c.defecto + (hasta - c.defecto) * 0.5 * Double(i) / 10)
                    guard await esperar(tope: 3, { m.editada !== antes }) != nil, let l = m.ultimaLatencia else { break }
                    lat.append(l)
                    cuerposPorPaso.append(MedidaVistas.cuerposDeslizador - cuerpos0)
                    inspectorPorPaso.append(MedidaVistas.cuerposInspector - inspector0)
                    menusPorPaso.append(MedidaVistas.menus - menus0)
                    contenidoPorPaso.append(MedidaVistas.contenidoInspector - contenido0)
                    seccionesPorPaso.append(MedidaVistas.secciones - secciones0)
                    if let e = m.ultimoMotor { mot.append(e) }
                    if let t = m.ultimasEtapas {
                        let f = { (x: Double) in String(format: "%.1f", x) }
                        etapas.append("r\(f(t.render)) c\(f(t.convert)) h\(f(t.histogram)) m\(f(t.overlay)) t\(f(t.total))")
                        if let e = m.ultimoMotor, e > 0.020 {
                            lentosMotor.append("\(c.id) paso \(i): motor \(f(e * 1000)) · \(etapas.last!)")
                        }
                    }
                    if let w = m.ultimaEspera {
                        espAntes.append(w.antes); espDespues.append(w.despues)
                        let t = Guion.segundosDesdeArranque()
                        if muestreo != nil {
                            pasosMuestreo.append(["espera_ms": w.despues * 1000, "fin": w.llegada, "quien": "\(c.id) paso \(i) a los \(String(format: "%.1f", t)) s"])
                        }
                        esperas.append((w.despues * 1000, "\(c.id) paso \(i) a los \(String(format: "%.1f", t)) s (desde A8 \(String(format: "%.1f", ProcessInfo.processInfo.systemUptime - arranque)) s)"))
                    }
                    if m.ultimaEscala < 1 { pequenos += 1 }
                    lados.append(m.ultimoLado)
                    // La geometría, medida en este paso: corregir la aberración recorta la foto (4240 → 4233 px), y con ella lo
                    // dibujado baja de 2052 a 2048,6 px, otro escalón de la regla.
                    if let g = dibujoAhora() {
                        let regla = ladoBorrador(dibujado: g.dibujado, lienzo: g.lienzo, nativo: g.nativo, escala: m.ultimaEscala)
                        if m.ultimoLado != regla {
                            fueraDeRegla.append("\(c.id) paso \(i): \(m.ultimoLado) px, la regla \(regla) (\(g))")
                        }
                    } else {
                        fueraDeRegla.append("\(c.id) paso \(i): sin visor que medir")
                    }
                    if let a = previos, let b = m.ultimosRevelados { revelados.append(b - a) }
                    previos = m.ultimosRevelados
                }
                // Se suelta como en la app: el arrastre acaba antes de volver al documento de partida.
                m.acabarArrastre()
                let antes = m.editada
                m.previsualizar(base)
                _ = await esperar(tope: 3) { m.editada !== antes }
                exige(lat.count >= 8, "A8: «\(c.nombre)» (\(c.id)): sólo \(lat.count) de 10 vistas (aviso: \(m.aviso ?? "-"))")
                let pasos = lat, motorPasos = mot
                lat.sort()
                mot.sort()
                guard !lat.isEmpty else { continue }
                todas += lat
                let p50 = lat[lat.count / 2], p95 = lat[min(lat.count - 1, lat.count * 95 / 100)]
                // Lo que tardó el motor en esa vista (el revelado y la imagen; sin colas ni el salto al hilo principal).
                let motor = mot.isEmpty ? -1 : (mot[mot.count / 2] * 10_000).rounded() / 10
                let termico = ["nominal", "fair", "serious", "critical"][min(3, ProcessInfo.processInfo.thermalState.rawValue)]
                filas.append(["id": c.id, "p50_ms": (p50 * 10_000).rounded() / 10, "p95_ms": (p95 * 10_000).rounded() / 10,
                              "motor_p50_ms": motor, "vista_por": m.ultimaVistaPor ?? "-", "termico": termico,
                              "espera_antes_p50_ms": Guion.mediana(espAntes), "espera_despues_p50_ms": Guion.mediana(espDespues),
                              "borradores_pequenos": pequenos, "lados_borrador": Array(Set(lados)).sorted(),
                              "pasos_con_otro_revelado": revelados.filter { $0 > 1 }.count])
                if p95 > Guion.topeA8 {
                    fuera.append("\(c.id) \(Int((p95 * 1000).rounded())) ms")
                    // Paso a paso, para ver si el paso que sale fuera es del motor o de la app (T036): la latencia, lo que tardó el
                    // motor y las dos esperas (hasta que el motor empieza; desde que acaba hasta el hilo principal).
                    let ms = { (v: [Double]) in v.map { ($0 * 10_000).rounded() / 10 } }
                    filas[filas.count - 1]["pasos_ms"] = ms(pasos)
                    filas[filas.count - 1]["motor_pasos_ms"] = ms(motorPasos)
                    filas[filas.count - 1]["espera_antes_pasos_ms"] = ms(espAntes)
                    filas[filas.count - 1]["espera_despues_pasos_ms"] = ms(espDespues)
                    filas[filas.count - 1]["revelados_pasos"] = revelados
                    filas[filas.count - 1]["etapas_pasos"] = etapas
                }
            }
        }
        latido.parar()
        MedidaHilo.parar()
        muestreo?.acabar(en: dir.appendingPathComponent("muestreo.json"), pasos: pasosMuestreo)
        let ocupado: Double = {
            guard let a = MedidaHilo.tramos.first?.desde, let b = MedidaHilo.tramos.last?.hasta, b > a else { return -1 }
            let suma = MedidaHilo.tramos.reduce(0.0) { $0 + Double($1.hasta - $1.desde) }
            return (suma / Double(b - a) * 1000).rounded() / 10
        }()
        let testigoFin = await testigoA8(m, base)
        if let marco = marcoPrevio { ventanaApp?.setFrame(marco, display: true) }
        exige(m.documento == base, "A8: el documento no volvió al de partida")
        exige(!filas.isEmpty, "A8: no se midió ningún deslizador")
        exige(dibujado > 0 && lienzo > 0, "A8: sin la geometría del visor (\(geometria))")
        exige(fueraDeRegla.isEmpty, "A8: borradores fuera de la regla de Lightcraft (T038, \(geometria)): \(fueraDeRegla.prefix(5))")
        exige(latido.maximo < 0.1, "A8: el hilo principal se paró \(Int(latido.maximo * 1000)) ms")
        exige(fuera.isEmpty, "A8: \(fuera.count) de \(filas.count) deslizadores pasan de 33 ms: \(fuera.prefix(5).joined(separator: ", "))")
        // Mover un deslizador no cambia ni los menús ni qué hay en el inspector: rehacerlos en cada paso costaba 2,6 de los 16,7 ms
        // (24-dic). Se cuenta, y no se cronometra, para que no dependa de cómo vaya el Mac.
        for (que, v) in [("los menús", menusPorPaso), ("el contenido del inspector", contenidoPorPaso), ("las secciones", seccionesPorPaso)] {
            exige(v.count { $0 > 0 } * 20 <= v.count, "A8: mover un deslizador rehace \(que) en \(v.count { $0 > 0 }) de \(v.count) pasos")
        }
        todas.sort()
        let peor = filas.compactMap { $0["p95_ms"] as? Double }.max() ?? -1
        paso("fluidez_a8", [
            "segundos": Date().timeIntervalSince(t0), "foto": "\(info.width) × \(info.height)",
            "lado_vista": max(m.editada?.width ?? 0, m.editada?.height ?? 0), "deslizadores": filas.count,
            "p50_todas_ms": todas.isEmpty ? -1 : (todas[todas.count / 2] * 10_000).rounded() / 10,
            "p95_peor_ms": peor, "fuera_de_a8": fuera.count, "a8_cumple": fuera.isEmpty && !filas.isEmpty,
            "hueco_max_hilo_principal_ms": (latido.maximo * 10_000).rounded() / 10, "por_deslizador": filas,
            "vista_por": m.ultimaVistaPor ?? "-",
            "testigo_inicio_motor_ms": testigoInicio, "testigo_fin_motor_ms": testigoFin,
            "ventana_visible_por_seccion": visibles, "geometria": geometria, "precalentados": m.precalentados,
            "cuerpos_deslizador_por_paso": { () -> [String: Int] in
                let v = cuerposPorPaso.sorted()
                guard !v.isEmpty else { return [:] }
                return ["p50": v[v.count / 2], "max": v.last!, "min": v.first!]
            }(),
            "pasos_que_rehacen": ["menus": menusPorPaso.count { $0 > 0 }, "inspector": contenidoPorPaso.count { $0 > 0 }, "secciones": seccionesPorPaso.count { $0 > 0 }],
            "hilo_principal_ocupado_pct": ocupado, "pasos_motor_lento": lentosMotor,
            "peores_esperas": esperas.sorted { $0.ms > $1.ms }.prefix(3).map { "\(String(format: "%.1f", $0.ms)) ms · \($0.quien)" },
            "cuerpos_inspector_por_paso": { () -> [String: Int] in
                let v = inspectorPorPaso.sorted()
                guard !v.isEmpty else { return [:] }
                return ["p50": v[v.count / 2], "max": v.last!, "min": v.first!]
            }(),
            "actividad_de_usuario": ProcessInfo.processInfo.environment["CEDAR_GUION_SIN_ACTIVIDAD"] != "1",
        ])
    }
}

/// T036: cuántas veces se evalúan los cuerpos de las vistas que más pesan en cada paso de un arrastre, para el guion.
@MainActor enum MedidaVistas {
    /// El cuerpo de un deslizador del inspector.
    static var cuerposDeslizador = 0
    /// El cuerpo del inspector entero.
    static var cuerposInspector = 0
    /// Lo que hay dentro de su formulario, que SwiftUI evalúa aparte, y los menús de la barra.
    static var contenidoInspector = 0
    static var menus = 0
    /// El cuerpo de una sección del revelado.
    static var secciones = 0
    /// Dónde queda cada miniatura de Studio en la ventana, cuando el guion lo pide (T088).
    static var apunta = false
    static var sitios: [Foto.ID: CGRect] = [:]
}

/// T036: los tramos en que el hilo principal trabaja (de despertar a volver a dormir), con dos observadores del bucle: el
/// de despertar, el primero; el de dormir, el último, para que entre lo que SwiftUI y Core Animation hacen antes de dormir.
@MainActor enum MedidaHilo {
    static var tramos: [(desde: UInt64, hasta: UInt64)] = []
    private static var desde: UInt64 = 0
    private static var observadores: [CFRunLoopObserver] = []
    static func empezar() {
        guard observadores.isEmpty else { return }
        tramos = []
        let despierta = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.afterWaiting.rawValue, true, CFIndex.min) { _, _ in
            MainActor.assumeIsolated { MedidaHilo.desde = DispatchTime.now().uptimeNanoseconds }
        }
        let duerme = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max) { _, _ in
            MainActor.assumeIsolated {
                if MedidaHilo.desde != 0 { MedidaHilo.tramos.append((MedidaHilo.desde, DispatchTime.now().uptimeNanoseconds)) }
                MedidaHilo.desde = 0
            }
        }
        for o in [despierta, duerme].compactMap({ $0 }) {
            CFRunLoopAddObserver(CFRunLoopGetMain(), o, .commonModes)
            observadores.append(o)
        }
    }
    static func parar() {
        for o in observadores { CFRunLoopRemoveObserver(CFRunLoopGetMain(), o, .commonModes) }
        observadores = []
    }
}
