import AppKit
import CedarKit

/// T069: las asas de las máscaras con las flechas, por la ventana. Cada una, contra el mismo arrastre del ratón; el criterio, en
/// `docs/PENDIENTES.md`. Hasta dónde llega un paso lo juzga el motor (`tests/mascaras_manos.rs`).
extension Guion {
    private static let izq: UInt16 = 123, der: UInt16 = 124, abajo: UInt16 = 125, arriba: UInt16 = 126

    func asasDeMascaraT069(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil && m.revelado != nil && !m.secciones.isEmpty }
        guard let w = ventanaApp, m.revelado != nil else { exige(false, "T069, asas: sin ventana o sin revelado de 0.2"); return }
        let (desplegadas, partida, t0) = (m.desplegadas, m.documento, Date())
        m.elegirControl(nil)
        (m.verAntes, m.comparar) = (false, false)
        m.desplegadas = [Modelo.seccionMascaras]
        var comparadas = 0
        for encuadre in ["derecha", "girada y con perspectiva"] {
            if encuadre != "derecha" {
                m.ordenRecorte("crop.straighten", ["angle": 5], nombre: "T069, ángulo")
                if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "geometry.vertical" }), let d = m.revelado {
                    m.previsualizar(c, enseñado: 30)
                    m.confirmar(c, desde: .proceso2(d))
                }
            }
            m.zoom(.ajustar)
            await finDeEvento("T069, asas, encuadre")
            try? await Task.sleep(for: .milliseconds(400))
            for (clase, a, b, asas) in [("linear", CGPoint(x: 0.35, y: 0.3), CGPoint(x: 0.6, y: 0.65), [0, 1, 2]),
                                        ("radial", CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.68, y: 0.6), [0, 1, 2, 3, 4, 5])] {
                await dibuja(clase, a, b, m)
                exige(m.asaMascara == nil, "T069, asas: recién dibujada ya hay una elegida")
                for (k, asa) in asas.enumerated() {
                    // Un lado se mueve a lo largo de su eje, y el giro, de través.
                    let teclas: [UInt16] = clase == "linear" || asa == 0 ? [[Self.der, Self.abajo, Self.izq][k % 3]] : [asa % 2 == 1 && asa != 5 ? Self.der : Self.abajo]
                    for t in teclas { await ratonYFlecha(m, w, asa: asa, tecla: t, "\(encuadre), \(clase), asa \(asa)") }
                    comparadas += teclas.count
                }
            }
        }
        await mantenidaT069(m, w)
        await quienMandaT069(m, w)
        m.confirmar(partida, desde: m.documento, nombre: "T069, asas")
        await finDeEvento("T069, asas, fin")
        // Al cambiar de foto se suelta, y la flecha vuelve a ser la foto de al lado.
        m.desplegadas = desplegadas
        paso("asas_mascara_t069", ["segundos": Date().timeIntervalSince(t0), "comparadas": comparadas])
    }

    private func dibuja(_ clase: String, _ a: CGPoint, _ b: CGPoint, _ m: Modelo, flags: NSEvent.ModifierFlags = []) async {
        m.dibujarMascara(clase)
        exige(await esperar(tope: 4) { self.lienzo()?.mascaras?.dibujo.dibujando == true } != nil, "T069, asas: el visor no está para dibujar")
        guard let l = lienzo() else { return }
        let en = { (p: CGPoint) in CGPoint(x: p.x * l.bounds.width, y: p.y * l.bounds.height) }
        if let e = arrastrarEnVisor([en(a), en(CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)), en(b)], flags: flags) { exige(false, "T069, asas, dibujar: \(e)") }
        await finDeEvento("T069, asas, dibujar")
        _ = await esperar(tope: 4) { self.lienzo()?.mascaras?.dibujo.dibujando == false }
    }

    /// Dónde están todas las asas de la elegida.
    private func sitios(_ m: Modelo) -> [CGPoint] { m.vistaMascaras.first { $0.id == m.mascaraElegida }?.partes.flatMap { $0.asas.compactMap(\.en) } ?? [] }
    private func iguales(_ a: [CGPoint], _ b: [CGPoint], _ tolerancia: Double) -> Bool {
        !a.isEmpty && a.count == b.count && zip(a, b).allSatisfy { hypot($0.x - $1.x, $0.y - $1.y) < tolerancia }
    }

    /// La misma asa, diez pasos: con el ratón hasta donde la lleva la flecha, y con ⇧ y la flecha. El ratón además la elige.
    private func ratonYFlecha(_ m: Modelo, _ w: NSWindow, asa: Int, tecla k: UInt16, _ donde: String) async {
        guard let l = lienzo(), let id = m.mascaraElegida, let v = m.vistaMascaras.first(where: { $0.id == id }),
              let s = v.sitio(AgarreMascara(mascara: id, parte: 0, asa: asa)), let img = m.editada else {
            exige(false, "T069, \(donde): sin lienzo o sin asa")
            return
        }
        let doc = m.documento, tam = l.bounds.size, agarre = AgarreMascara(mascara: id, parte: 0, asa: asa)
        let p = VistaMascara.paso(dx: k == Self.izq ? -10 : k == Self.der ? 10 : 0, dy: k == Self.arriba ? -10 : k == Self.abajo ? 10 : 0,
                                  en: CGSize(width: img.width, height: img.height))
        let de = CGPoint(x: s.x * tam.width, y: s.y * tam.height), a = CGPoint(x: (s.x + p.dx) * tam.width, y: (s.y + p.dy) * tam.height)
        if let e = arrastrarEnVisor([de, CGPoint(x: (de.x + a.x) / 2, y: (de.y + a.y) / 2), a]) { exige(false, "T069, \(donde): \(e)") }
        await finDeEvento("T069, ratón, \(donde)")
        let (raton, nombre) = (sitios(m), undo?.undoActionName)
        exige(m.asaMascara == agarre && m.documento != doc, "T069, \(donde): el ratón deja elegida \(String(describing: m.asaMascara)), y cambia algo \(m.documento != doc)")
        exige(await esperar(tope: 2) { self.lienzo()?.mascaras?.dibujo.asa == agarre } != nil, "T069, \(donde): el aro no llega al visor")
        undo?.undo()
        await finDeEvento("T069, deshacer el ratón, \(donde)")
        exige(m.asaMascara == agarre, "T069, \(donde): deshacer suelta el asa")
        flecha(k, w, mayus: true)
        await finDeEvento("T069, flecha, \(donde)")
        exige(iguales(sitios(m), raton, 1e-5), "T069, \(donde): con la flecha \(sitios(m)), con el ratón \(raton)")
        exige(undo?.undoActionName == nombre, "T069, \(donde): el paso se llama «\(undo?.undoActionName ?? "-")», no «\(nombre ?? "-")»")
        undo?.undo()
        await finDeEvento("T069, deshacer la flecha, \(donde)")
        exige(m.documento == doc, "T069, \(donde): un deshacer no devuelve lo de antes de la flecha")
    }

    /// Mantenerla diez veces deja lo mismo que ⇧ una, en un paso; dos pulsaciones, dos; una elipse casi redonda sigue siéndolo; y de
    /// través, en un lado, nada.
    private func mantenidaT069(_ m: Modelo, _ w: NSWindow) async {
        m.zoom(.ajustar)
        let id = m.mascaraElegida ?? -1, doc = m.documento
        m.elegirAsaMascara(AgarreMascara(mascara: id, parte: 0, asa: 0))
        flecha(Self.der, w, mayus: true)
        await finDeEvento("T069, ⇧→")
        let diez = sitios(m)
        undo?.undo()
        await finDeEvento("T069, deshacer ⇧→")
        flecha(Self.der, w, repeticiones: 9)
        await finDeEvento("T069, mantenida")
        exige(iguales(sitios(m), diez, 1e-6), "T069: mantenida diez veces \(sitios(m)), con ⇧ una \(diez)")
        await capturar("11_mascara_asa")
        undo?.undo()
        await finDeEvento("T069, deshacer la mantenida")
        exige(m.documento == doc, "T069: una flecha mantenida deja más de un paso de deshacer")
        flecha(Self.der, w)
        await finDeEvento("T069, una")
        let una = m.documento
        flecha(Self.der, w)
        await finDeEvento("T069, dos")
        undo?.undo()
        await finDeEvento("T069, deshacer una de dos")
        exige(m.documento == una && una != doc, "T069: dos pulsaciones no son dos pasos")
        undo?.undo()
        await finDeEvento("T069, deshacer la otra")
        // Un círculo puesto con ⇧, en la foto derecha: un lado se estira solo, y de través no cambia.
        m.ordenRecorte("crop.straighten", ["angle": 0], nombre: "T069, derecha")
        _ = await esperar(tope: 3) { m.editada != nil }
        try? await Task.sleep(for: .milliseconds(300))
        await dibuja("radial", CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.6, y: 0.6), m, flags: .shift)
        _ = await esperar(tope: 3) { m.vistaMascaras.contains { $0.id == m.mascaraElegida } }
        guard let r = m.mascaraElegida else { exige(false, "T069: sin el radial del centro"); return }
        m.elegirAsaMascara(AgarreMascara(mascara: r, parte: 0, asa: 1))
        let antes = sitios(m), docRadial = m.documento
        if let img = m.editada, antes.count == 6 {
            let (rx, ry) = ((antes[1].x - antes[0].x) * Double(img.width), (antes[2].y - antes[0].y) * Double(img.height))
            exige(abs(abs(rx) - abs(ry)) < 1.5, "T069: con ⇧ no salió un círculo: \(rx) × \(ry)")
        }
        flecha(Self.der, w)
        await finDeEvento("T069, un lado")
        let luego = sitios(m)
        exige(antes.count == 6 && luego.count == 6 && hypot(luego[1].x - antes[1].x, luego[1].y - antes[1].y) > 5e-4
                && iguales([antes[2], antes[4]], [luego[2], luego[4]], 1e-6), "T069: estirar un lado un paso mueve los otros: \(antes) y \(luego)")
        undo?.undo()
        await finDeEvento("T069, deshacer un lado")
        flecha(Self.der, w, mods: .option)
        await finDeEvento("T069, ⌥→")
        exige(sitios(m).count == 6 && hypot(sitios(m)[2].x - antes[2].x, sitios(m)[2].y - antes[2].y) > 1e-4, "T069: con ⌥ no guarda la proporción")
        undo?.undo()
        await finDeEvento("T069, deshacer ⌥→")
        exige(m.documento == docRadial, "T069: un paso de un lado no se deshace")
    }

    /// Una flecha apretada (sin soltar) mientras se cambia de foto o de versión: el paso es de la que se deja, y la otra no cambia.
    private func aMediasT069(_ m: Modelo, mascara: Int64, foto: Int64, otra: Int64, aprieta: () -> Void) async {
        guard let b = m.biblioteca, let principal = m.versionActual else { exige(false, "T069: sin biblioteca o sin versión"); return }
        func movida() -> Documento {
            m.elegirMascara(mascara)
            m.elegirAsaMascara(AgarreMascara(mascara: mascara, parte: 0, asa: 0))
            let antes = m.documento
            aprieta()
            exige(m.documento != antes, "T069, a medias: la flecha no movió el asa")
            return m.documento
        }
        let suya = try? b.documento(foto: otra)
        var d = movida()
        await m.seleccionar(otra)
        exige((try? b.documento(foto: otra)) == suya, "T069: con la flecha apretada, la foto nueva se queda el revelado de la que se deja")
        exige((try? b.documento(foto: foto)) == d, "T069: con la flecha apretada, el paso no se guarda en su foto")
        await m.seleccionar(foto)
        _ = await esperar(tope: 5) { m.seleccion == foto && m.editada != nil && m.revelado != nil }

        guard let nueva = try? b.crearVersion(foto: foto, nombre: "T069, a medias", d) else { exige(false, "T069: sin versión nueva"); return }
        let docPrincipal = d
        m.releerVersiones()
        d = movida()
        m.elegirVersion(principal)
        await finDeEvento("T069, otra versión")
        exige((try? b.documento(version: nueva.id)) == d, "T069: con la flecha apretada, el paso no se guarda en su versión")
        exige(m.documento == docPrincipal && (try? b.documento(version: principal.id)) == docPrincipal, "T069: con la flecha apretada, la otra versión cambia")
        exige(m.pulsacion == nil && m.undoManager?.undoActionName != "Mover la máscara", "T069: queda un paso de la otra versión: \(m.undoManager?.undoActionName ?? "-")")
        exige(m.undoManager?.isUndoRegistrationEnabled == true, "T069: deshacer se queda apagado")
        try? b.borrarVersion(nueva.id)
        m.releerVersiones()
    }

    /// Tab, Esc y quién se queda la flecha: un deslizador, un campo de texto, otra máscara, la sección cerrada, otra foto.
    private func quienMandaT069(_ m: Modelo, _ w: NSWindow) async {
        func evento(_ c: String, _ k: UInt16, _ f: NSEvent.ModifierFlags = []) -> NSEvent? {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: f, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                             context: nil, characters: c, charactersIgnoringModifiers: c, isARepeat: false, keyCode: k)
        }
        func suya(_ k: UInt16, _ f: NSEvent.ModifierFlags = []) -> Bool? { evento("\u{F703}", k, f).map { m.teclaAsaMascara($0) } }
        guard let id = m.mascaraElegida else { exige(false, "T069: sin máscara elegida"); return }
        let doc = m.documento, primera = AgarreMascara(mascara: id, parte: 0, asa: 0)
        m.elegirAsaMascara(primera)
        // Con el acceso total por teclado, tras la última Tab sigue por la ventana.
        if !NSApp.isFullKeyboardAccessEnabled {
            var vistas: [Int] = []
            for _ in 0..<6 {
                tecla("\t", 48, w)
                vistas.append(m.asaMascara?.asa ?? -1)
            }
            exige(vistas == [1, 2, 3, 4, 5, 0], "T069: Tab recorre \(vistas)")
            tecla("\t", 48, w, .shift)
            exige(m.asaMascara?.asa == 5, "T069: ⇧Tab va a \(String(describing: m.asaMascara))")
        }
        exige(suya(Self.der, .command) == false && m.documento == doc, "T069: ⌘→ mueve el asa")
        tecla("\u{1b}", 53, w)
        exige(m.asaMascara == nil && m.mascaraElegida == id && suya(Self.der) == false, "T069: Esc no la suelta, o suelta la máscara")
        m.elegirAsaMascara(primera)
        m.elegirControl("mascara.exposure")
        exige(m.asaMascara == nil, "T069: elegir un deslizador no suelta el asa")
        m.elegirAsaMascara(primera)
        exige(m.controlElegido == nil, "T069: elegir un asa no suelta el deslizador")
        // Escribiendo en un campo, las teclas son suyas.
        let campo = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 20))
        w.contentView?.addSubview(campo)
        _ = w.makeFirstResponder(campo)
        exige(suya(Self.der) == false && evento("\t", 48).map { m.teclaAsaMascara($0) } == false && m.documento == doc, "T069: escribiendo en un campo, el asa se queda las teclas")
        _ = w.makeFirstResponder(nil)
        campo.removeFromSuperview()
        if let otra = m.mascaras.first(where: { $0.id != id }) {
            m.elegirMascara(otra.id)
            exige(m.asaMascara == nil, "T069: elegir otra máscara no suelta el asa")
            m.elegirMascara(id)
        } else { exige(false, "T069: sin otra máscara") }
        m.elegirAsaMascara(primera)
        m.dibujarMascara("linear")
        exige(m.asaMascara == nil, "T069: coger la herramienta de dibujar no suelta el asa")
        m.dibujarMascara(nil)
        m.elegirAsaMascara(primera)
        m.desplegadas = []
        exige(m.asaMascara == nil && suya(Self.der) == false, "T069: con la sección cerrada, el asa sigue elegida")
        m.desplegadas = [Modelo.seccionMascaras]
        // Deshacer se lleva la máscara, y con ella el asa: la flecha ya no es suya.
        m.elegirAsaMascara(primera)
        undo?.undo()
        await finDeEvento("T069, deshacer el radial")
        exige(!m.mascaras.contains { $0.id == id } && suya(Self.der) == false && m.asaMascara == nil, "T069: sin la máscara, su asa sigue elegida: \(String(describing: m.asaMascara))")
        // Sin asa elegida, la flecha es la foto de al lado, y el asa no pasa de una foto a otra.
        let orden = m.ordenStudio, foto = m.seleccion
        if let a = m.mascaraElegida ?? m.mascaras.first?.id, orden.count > 1, let i = orden.firstIndex(where: { $0.id == foto }) {
            m.elegirMascara(a)
            m.elegirAsaMascara(AgarreMascara(mascara: a, parte: 0, asa: 0))
            tecla("\u{1b}", 53, w)
            let hacia = i + 1 < orden.count ? Self.der : Self.izq
            flecha(hacia, w)
            exige(await esperar(tope: 5) { m.seleccion != foto } != nil, "T069: sin asa elegida, la flecha no cambió de foto")
            if let foto {
                await m.seleccionar(foto)
                _ = await esperar(tope: 5) { m.seleccion == foto && m.editada != nil && !m.mascaras.isEmpty }
                m.elegirMascara(a)
                m.elegirAsaMascara(AgarreMascara(mascara: a, parte: 0, asa: 0))
                await m.seleccionar(orden[i + 1 < orden.count ? i + 1 : i - 1].id)
                exige(m.asaMascara == nil, "T069: al cambiar de foto sigue el asa")
                await m.seleccionar(foto)
                _ = await esperar(tope: 5) { m.seleccion == foto && m.editada != nil && m.revelado != nil }
                await aMediasT069(m, mascara: a, foto: foto, otra: orden[i + 1 < orden.count ? i + 1 : i - 1].id) { _ = suya(Self.der) }
            }
        } else { exige(false, "T069: sin otra foto a la que pasar") }
    }
}
