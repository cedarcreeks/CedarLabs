import AppKit
import CedarKit

/// Apagar, encender y restablecer una sección (T083), por la app: el ojo sale cuando toca, no despliega la sección, y cada gesto es un
/// paso. Cómo queda la foto lo juzga el motor.
extension Guion {
    func seccionesT083(_ m: Modelo, _ digital: Foto) async {
        guard let w = ventanaApp else { return exige(false, "secciones: sin ventana") }
        await m.seleccionar(digital.id)
        if m.revelado == nil { m.pasarARevelado02() }
        exige(await esperar(tope: 5) { m.revelado != nil && m.editada != nil } != nil, "secciones: la foto no se abre")
        m.restablecer()
        await finDeEvento("secciones, a cero")
        let (desplegadas, espacio) = (m.desplegadas, m.espacio)
        defer { (m.desplegadas, m.espacio) = (desplegadas, espacio) }
        m.espacio = .darkroom
        m.desplegadas = ["luz"]
        await finDeEvento("secciones, abierta")
        w.makeFirstResponder(nil)

        /// El botón de la cabecera, donde se ve: SwiftUI no lo hace con un `NSButton`, así que se busca por accesibilidad.
        func boton(_ nombre: String) -> NSRect? {
            func busca(_ x: Any, _ n: Int) -> NSRect? {
                guard n < 60, let a = x as? NSAccessibilityProtocol else { return nil }
                if a.accessibilityRole() == .button, a.accessibilityLabel() == nombre { return a.accessibilityFrame() }
                for h in a.accessibilityChildren() ?? [] { if let r = busca(h, n + 1) { return r } }
                return nil
            }
            return busca(w, 0)
        }
        func clicEn(_ nombre: String, si no: () -> Void) async -> Bool {
            guard let r = boton(nombre) else { no(); return false }
            let p = w.convertPoint(fromScreen: NSPoint(x: r.midX, y: r.midY))
            for t in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                if let e = NSEvent.mouseEvent(with: t, location: p, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                              windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) { NSApp.postEvent(e, atStart: false) }
            }
            try? await Task.sleep(for: .milliseconds(150))
            return true
        }
        func unPaso(_ que: String, desde antes: DocumentoRevelado?, nombre: String) async {
            await finDeEvento("secciones, \(que)")
            let despues = m.revelado
            exige(despues != antes && undo?.undoActionName == nombre, "secciones, \(que): el paso es «\(undo?.undoActionName ?? "-")», y no «\(nombre)»")
            undo?.undo()
            exige(m.revelado == antes, "secciones, \(que): un deshacer no vuelve a lo de antes")
            await finDeEvento("secciones, \(que), deshecho")
            undo?.redo()
            exige(m.revelado == despues, "secciones, \(que): rehacer no lo deja igual")
            await finDeEvento("secciones, \(que), rehecho")
        }
        func fijar(_ id: String, _ v: Double) async {
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == id }) else { return exige(false, "secciones: no hay \(id)") }
            let antes = m.documento
            m.previsualizar(c, enseñado: v)
            m.confirmar(c, desde: antes)
            await finDeEvento("secciones, \(id)")
        }

        exige(boton("Apagar «Luz»") == nil && !m.estadoSecciones.values.contains(where: \.tocada), "secciones: sin tocar nada ya sale el ojo")
        await fijar("light.exposure", 1)
        await fijar("grain.amount", 60)
        exige(m.estadoSecciones.filter(\.value.tocada).keys.sorted() == ["grano", "luz"], "secciones: tocadas, \(m.estadoSecciones.filter(\.value.tocada).keys.sorted())")
        let alaVista = boton("Apagar «Luz»") != nil && boton("Apagar «Grano»") != nil
        paso("secciones_ojos_por_accesibilidad", ["ok": alaVista])
        await capturar("83_secciones")

        // El ojo de una sección plegada la apaga sin abrirla.
        let entera = m.revelado
        let porBoton = await clicEn("Apagar «Grano»") { m.alternarSeccion("grano") }
        exige(await esperar(tope: 3) { m.seccionApagada("grano") } != nil, "secciones: el ojo no apaga el grano (por el botón: \(porBoton))")
        exige(m.desplegadas == ["luz"], "secciones: apagarla la despliega: \(m.desplegadas)")
        await unPaso("apagar", desde: entera, nombre: "Apagar «Grano»")
        exige(m.titulosApagados == ["Grano"], "secciones: apagadas, \(m.titulosApagados)")
        await capturar("83_secciones_grano_apagado")

        // Lo de una sección apagada se ve apagado y dice por qué, y moverlo la enciende.
        let sinGrano = m.revelado
        m.alternarSeccion("luz")
        await unPaso("apagar la luz", desde: sinGrano, nombre: "Apagar «Luz»")
        guard let contraste = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.contrast" }) else { return exige(false, "secciones: sin contraste") }
        exige(!m.activo(contraste) && m.motivo(contraste).contains("apagada") && m.celdasDesalineadas().distintas.isEmpty, "secciones: el contraste no se ve apagado")
        await capturar("83_secciones_luz_apagada")
        exige(m.notaDeApagadas(soloLaActiva: true, conApagadas: 0) == "Se exporta sin «Luz» y «Grano»: están apagadas en esta foto.", "secciones: al exportar dice \(m.notaDeApagadas(soloLaActiva: true, conApagadas: 0) ?? "-")")
        m.abrirHojaExportar()
        exige(await esperar(tope: 3) { w.attachedSheet != nil } != nil && m.hojaExportar?.conApagadas == 1, "secciones: la hoja de exportar cuenta \(m.hojaExportar?.conApagadas ?? -1)")
        await capturar("83_secciones_exportar")
        m.hojaExportar = nil
        _ = await esperar(tope: 3) { w.attachedSheet == nil }
        await fijar("light.contrast", 25)
        exige(!m.seccionApagada("luz") && m.seccionApagada("grano") && m.valorDocumento("light.exposure") == 1 && m.activo(contraste), "secciones: mover el contraste no enciende la luz con lo que tenía")

        // Restablecerla: sus valores, a cero, y el ojo se va.
        let conLuz = m.revelado
        let reset = await clicEn("Restablecer «Luz»") { m.cambiarSeccion(.restablecer, "luz") }
        exige(await esperar(tope: 3) { m.valorDocumento("light.exposure") == 0 } != nil, "secciones: no se restablece (por el botón: \(reset))")
        await unPaso("restablecer", desde: conLuz, nombre: "Restablecer «Luz»")
        exige(m.estadoSecciones["luz"] == EstadoSeccion(tocada: false, apagada: false) && boton("Apagar «Luz»") == nil && m.seccionApagada("grano"), "secciones: restablecida, sigue \(m.estadoSecciones["luz"] as Any)")
        paso("secciones", ["ok": true, "por_botones": porBoton && reset])
        m.restablecer()
        exige(!m.seccionApagada("grano") && m.restablecido, "secciones: restablecer la foto deja algo apagado")
        await finDeEvento("secciones, fin")
    }
}
