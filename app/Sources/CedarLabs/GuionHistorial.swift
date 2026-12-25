import AppKit
import CedarKit
import Foundation

/// El historial de una foto (T084) por la app: la lista al día tras cada gesto, un clic que vuelve, lo que llega sin abrir la foto, y
/// cada versión con la suya. Con ficheros propios, en una carpeta temporal.
extension Guion {
    func historialT084(_ m: Modelo) async {
        guard let b = m.biblioteca, let w = ventanaApp, let origen = m.fotos.first(where: { $0.nombre == "srgb_q90.jpg" }) else {
            return exige(false, "historial: sin biblioteca, ventana o la foto de partida")
        }
        let fm = FileManager.default, carpeta = fm.temporaryDirectory.appendingPathComponent("t084-\(getpid())")
        var urls: [URL] = []
        do {
            try fm.createDirectory(at: carpeta, withIntermediateDirectories: true)
            let base = try Data(contentsOf: URL(fileURLWithPath: origen.path))
            for k in 1...2 {
                let u = carpeta.appendingPathComponent("historial_\(k).jpg")
                try (base + Data("t084-\(k)".utf8)).write(to: u)
                urls.append(u)
            }
        } catch { return exige(false, "historial: \(error)") }
        w.makeFirstResponder(nil)
        m.quitarFiltro()
        let (deAntes, espacio, desplegado) = (m.seleccion, m.espacio, m.historialDesplegado)
        await m.importar(urls)
        _ = await esperar(tope: 10) { m.editada != nil && m.fotos.filter { $0.nombre.hasPrefix("historial_") }.count == 2 }
        let ids = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent }?.id }
        guard ids.count == 2 else { return exige(false, "historial: se importaron \(ids.count) de 2") }
        func abrir(_ id: Int64) async {
            await m.seleccionar(id)
            exige(await esperar(tope: 8) { m.seleccion == id && m.editada != nil && m.revelado != nil } != nil, "historial: la foto no se abre")
            await finDeEvento("historial, abierta")
        }
        /// Lo que se ve es lo que hay en la biblioteca, y el puesto es el revelado de ahora.
        func alDia(_ que: String) {
            guard let v = m.versionActual else { return exige(m.historial.isEmpty, "historial, \(que): sin versión y con pasos") }
            let suyo = (try? b.historial(version: v.id)) ?? []
            exige(m.historial == suyo && !suyo.isEmpty, "historial, \(que): la lista dice \(m.historial.map(\.name)) y la biblioteca \(suyo.map(\.name))")
            let puestos = suyo.filter(\.current)
            exige(puestos.count == 1 && (try? b.documentoDelPaso(version: v.id, puestos[0].seq)) == m.documento, "historial, \(que): el puesto no es lo que se ve")
        }
        func fijar(_ id: String, _ v: Double) async {
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == id }) else { return exige(false, "historial: no hay \(id)") }
            let antes = m.documento
            m.previsualizar(c, enseñado: v)
            m.confirmar(c, desde: antes)
            await finDeEvento("historial, \(id)")
            alDia(id)
        }
        /// La fila de un paso, leída en la ventana, debajo del rótulo de la lista: SwiftUI no la hace con un `NSButton`.
        func fila(_ nombre: String) -> NSPoint? {
            guard let v = w.contentView else { return nil }
            func alto(_ r: NSRect) -> CGFloat { v.isFlipped ? r.midY : -r.midY }
            let todo = leido(v)
            guard let rotulo = todo.first(where: { $0.texto.contains("Historial") })?.caja,
                  let c = todo.filter({ $0.texto.hasPrefix(nombre) && alto($0.caja) > alto(rotulo) }).min(by: { alto($0.caja) < alto($1.caja) })?.caja else { return nil }
            return v.convert(NSPoint(x: c.midX, y: c.midY), to: nil)
        }

        m.espacio = .darkroom
        m.historialDesplegado = true
        await abrir(ids[0])
        exige(m.historial.isEmpty, "historial: una foto sin tocar ya tiene pasos")
        let inicial = m.documento
        await fijar("light.exposure", 0.5)
        let conLuz = m.documento
        await fijar("light.contrast", 20)
        await fijar("light.exposure", 1)
        m.restablecer()
        await finDeEvento("historial, restablecer")
        // Restablecer una foto que empezó así es volver a su primer paso.
        alDia("restablecer")
        exige(m.historial.count == 4 && m.historial.first?.current == true && m.documento == inicial, "historial: restablecer deja \(m.historial.map { "\($0.name)\($0.current ? "*" : "")" })")
        guard m.historial.count == 4 else { return }
        let nombres = m.historial.map(\.name)
        await capturar("91_historial")

        // Un clic en la fila del segundo paso: la foto vuelve, y es un paso de deshacer.
        if let r = fila(nombres[2]) {
            clic(r, w)
            let volvio = await esperar(tope: 3) { m.historial.firstIndex(where: \.current) == 2 } != nil
            exige(volvio, "historial: el clic en «\(nombres[2])» deja puesto el \(m.historial.firstIndex(where: \.current) ?? -1)")
        } else { exige(false, "historial: no está la fila «\(nombres[2])»") }
        m.irAlPaso(m.historial[1])
        await finDeEvento("historial, al segundo")
        alDia("al segundo")
        exige(m.documento == conLuz && m.historial.count == 4 && undo?.undoActionName == "Volver a «\(nombres[1])»",
              "historial: volver deja \(m.historial.count) pasos y deshace «\(undo?.undoActionName ?? "-")»")
        undo?.undo()
        await finDeEvento("historial, deshecho")
        alDia("deshecho")
        exige(m.historial.count == 4 && m.historial.firstIndex(where: \.current) == 2, "historial: deshacer no vuelve al tercero")
        // Con las órdenes del menú, y en los extremos no hacen nada.
        for (n, quiere) in [(-1, 1), (-1, 0), (-1, 0), (1, 1), (1, 2), (1, 3), (1, 3)] {
            m.pasoVecino(n)
            await finDeEvento("historial, vecino")
            exige(m.historial.firstIndex(where: \.current) == quiere, "historial: el paso vecino es el \(m.historial.firstIndex(where: \.current) ?? -1), y no el \(quiere)")
        }
        // Tocar algo desde un paso viejo no borra los de después.
        m.irAlPaso(m.historial[1])
        await finDeEvento("historial, otra vez al segundo")
        await fijar("light.contrast", -30)
        exige(m.historial.count == 5 && m.historial.map(\.name).prefix(4) == nombres.prefix(4) && m.historial.last?.current == true, "historial: seguir desde un paso viejo deja \(m.historial.map(\.name))")

        // Diez toques de flecha seguidos son una fila, y se vuelve a uno de en medio con el menú.
        if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) {
            let antes = m.historial.count
            m.elegirControl(c.id)
            for _ in 0..<10 { tecla(String(UnicodeScalar(NSRightArrowFunctionKey)!), 124, w, [.numericPad, .function]) }
            await finDeEvento("historial, diez toques")
            alDia("diez toques")
            let f = Historial.filas(m.historial)
            exige(m.historial.count == antes + 10 && f.last?.titulo == "Exposición ×10" && f.last?.puesta == true, "historial: diez toques dejan \(f.map(\.titulo))")
            await capturar("92_historial_toques")
            m.pasoVecino(-4)
            await finDeEvento("historial, uno de en medio")
            exige(Historial.filas(m.historial).last?.puesta == true && m.historial.firstIndex(where: \.current) == antes + 5, "historial: no vuelve a uno de en medio")
            m.irAlPaso(m.historial[antes - 1])
            await finDeEvento("historial, antes de los toques")
        } else { exige(false, "historial: no hay exposición") }
        let conToques = m.historial.count

        // Lo que se pega sin abrirla queda en la suya, con su nombre.
        m.elegidas = [ids[0], ids[1]]
        m.gruposElegidos = Set(Modelo.grupos.map(\.id))
        m.sincronizar()
        await finDeEvento("historial, sincronizar")
        m.elegidas = [ids[0]]
        await abrir(ids[1])
        alDia("la otra foto")
        exige(m.historial.map(\.name) == ["Al empezar", "Sincronizar ajustes"], "historial: la otra foto tiene \(m.historial.map(\.name))")

        // Una versión nueva empieza su lista, y la otra conserva la suya.
        await abrir(ids[0])
        exige(m.historial.count == conToques, "historial: al volver a la foto, \(m.historial.count) pasos")
        if let v = m.versionActual, let nueva = try? b.crearVersion(foto: ids[0], nombre: "Otra", m.documento) {
            m.cambiarDeVersion(documento: m.documento, foto: ids[0])
            alDia("versión nueva")
            exige(m.versionActual?.id == nueva.id && m.historial.map(\.name) == ["Versión nueva"], "historial: la versión nueva tiene \(m.historial.map(\.name))")
            m.elegirVersion(v)
            await finDeEvento("historial, la primera versión")
            alDia("la primera versión")
            exige(m.historial.count == conToques, "historial: la primera versión tiene \(m.historial.count) pasos")
        } else { exige(false, "historial: no se pudo crear otra versión") }

        // Plegada no se lee, y al abrirla está al día.
        m.historialDesplegado = false
        await fijarPlegada()
        func fijarPlegada() async {
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { return }
            let antes = m.documento
            m.previsualizar(c, enseñado: -1.25)
            m.confirmar(c, desde: antes)
            await finDeEvento("historial, plegada")
        }
        exige(m.historial.isEmpty, "historial: plegada, y se lee")
        m.historialDesplegado = true
        await finDeEvento("historial, desplegada")
        alDia("al desplegarla")
        exige(m.historial.count == conToques + 1, "historial: al desplegarla, \(m.historial.count) pasos")
        // Deshacer una marca puede llevar a otra foto, y con el cambio se vacían los pasos de la de antes (DT008): rehacer ya no trae
        // su ajuste, y sigue en su historial (T090).
        _ = try? b.marcar([(ids[1], MarcasFoto(estrellas: 4))])
        m.recargarBiblioteca()
        await abrir(ids[0])
        m.marcar(.estrellas(4))
        m.ponerFiltro(FiltroFotos(estrellas: 4))
        await finDeEvento("historial, con filtro")
        if m.seleccion == ids[0], let v = m.versionActual, let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) {
            let sinEl = m.documento
            m.previsualizar(c, enseñado: 0.65)
            m.confirmar(c, desde: sinEl)
            await finDeEvento("historial, el ajuste")
            let conEl = m.documento
            m.undoManager?.undo()
            m.undoManager?.undo()
            exige(await esperar(tope: 8) { m.seleccion == ids[1] && m.editada != nil } != nil, "historial: al deshacer la marca sigue activa \(String(describing: m.seleccion))")
            while m.undoManager?.canRedo == true { m.undoManager?.redo() }
            await finDeEvento("historial, rehecho")
            exige((try? b.documento(version: v.id)) == sinEl, "historial: rehacer trajo el ajuste de la otra foto, y sus pasos se vacían")
            let pasos = ((try? b.historial(version: v.id)) ?? []).compactMap { try? b.documentoDelPaso(version: v.id, $0.seq) }
            exige(conEl != sinEl && pasos.contains(conEl), "historial: el ajuste deshecho no está entre los \(pasos.count) pasos")
        } else { exige(false, "historial: con 4 estrellas la activa es \(String(describing: m.seleccion))") }
        m.quitarFiltro()
        await finDeEvento("historial, sin filtro")
        exige(m.aviso == nil, "historial: queda un aviso delante: \(m.aviso ?? "")")
        paso("historial_t084", ["pasos": m.historial.map(\.name)])

        m.quitar(ids)
        await finDeEvento("historial, limpio")
        exige(m.historial.isEmpty || !ids.contains(m.seleccion ?? 0), "historial: quedan los pasos de una quitada")
        try? fm.removeItem(at: carpeta)
        (m.espacio, m.historialDesplegado) = (espacio, desplegado)
        if let deAntes, m.fotos.contains(where: { $0.id == deAntes }) { await m.seleccionar(deAntes) }
    }
}
