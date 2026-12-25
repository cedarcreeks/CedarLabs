import AppKit
import CedarKit
import Foundation

/// Elegir las fotos (T078, 24-dic) por la app: las teclas, el menú, el deshacer, el filtro y lo que no debe marcar nada.
extension Guion {
    func elegirT078(_ m: Modelo) async {
        guard let b = m.biblioteca, let w = ventanaApp, m.fotos.count >= 3 else { return exige(false, "elegir: sin biblioteca, ventana o fotos") }
        let tres = Array(m.fotos.prefix(3)), ids = tres.map(\.id), antes = tres.map { ($0.id, $0.roll_id, $0.number) }
        let rollo: Carrete
        do {
            rollo = try b.crearCarrete(DatosCarrete(name: "Elegir"))
            for (k, id) in ids.enumerated() { _ = try b.colocar(foto: id, carrete: rollo.id, numero: Int64(k + 1)) }
        } catch { return exige(false, "elegir: \(error)") }
        m.recargarBiblioteca()
        defer {
            m.quitarFiltro()
            _ = try? b.marcar(ids.map { ($0, MarcasFoto()) })
            for (id, r, n) in antes { _ = try? b.colocar(foto: id, carrete: r, numero: n) }
            m.borrarCarrete(rollo)
        }
        /// Lo que hay en la biblioteca, leído de ella y no del modelo.
        func marcas() -> [MarcasFoto] { ids.compactMap { id in (try? b.fotos())?.first { $0.id == id }?.marcas } }
        func esperarActiva(_ id: Int64, _ que: String) async {
            exige(await esperar(tope: 5) { m.seleccion == id && m.editada != nil } != nil, "elegir: \(que): la activa es \(String(describing: m.seleccion)) y no \(id)")
        }
        let buena = MarcasFoto(marca: .buena), nada = MarcasFoto()
        let menu = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Número del fotograma…" } == true }?.title ?? "-"

        // M1 y M3: en Studio, a las dos elegidas; un paso de deshacer, y rehacer.
        w.makeFirstResponder(nil)
        m.espacio = .studio
        await m.pulsar(ids[0], [])
        await esperarActiva(ids[0], "la primera")
        await m.pulsar(ids[1], .shift)
        await finDeEvento("dos elegidas")
        exige(await esperar(tope: 5) { self.activaEnMenus([menu, "Marcar las 2 elegidas"]) == true } != nil, "elegir: el menú no dice que son dos")
        tecla("z", 6, w)
        await finDeEvento("Z")
        exige(marcas() == [buena, buena, nada], "elegir: Z a dos deja \(marcas())")
        exige(m.undoManager?.undoActionName == "Marcar como buena", "elegir: el paso es «\(m.undoManager?.undoActionName ?? "-")»")
        m.undoManager?.undo()
        exige(marcas() == [nada, nada, nada], "elegir: ⌘Z deja \(marcas())")
        m.undoManager?.redo()
        exige(marcas() == [buena, buena, nada], "elegir: rehacer deja \(marcas())")
        await finDeEvento("rehacer")

        // En Darkroom, sólo a la que se ve; con ⇧ avanza, también con dos teclas sin esperar a que se abra la siguiente.
        m.espacio = .darkroom
        await finDeEvento("Darkroom")
        tecla("·", 20, w, [.shift])
        tecla("·", 20, w, [.shift])
        exige(marcas().map(\.estrellas) == [3, 3, 0], "elegir: ⇧3 dos veces seguidas deja \(marcas())")
        await esperarActiva(ids[2], "⇧3 dos veces")
        tecla("X", 7, w, [.shift])
        await finDeEvento("⇧X en la última")
        exige(marcas()[2].marca == .descartada && m.seleccion == ids[2], "elegir: ⇧X en la última: \(marcas()), activa \(String(describing: m.seleccion))")
        tecla("u", 32, w, [.command])
        exige(marcas()[2].marca == .descartada, "elegir: ⌘U quitó la marca")
        exige(w.subtitle == "Descartada", "elegir: bajo el título pone «\(w.subtitle)»")
        await capturar("78_elegir_darkroom")

        // M6: un 5 tecleado en un campo del inspector no puntúa, y con el recorte abierto X no descarta.
        await m.seleccionar(ids[0])
        await esperarActiva(ids[0], "otra vez la primera")
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.revelado != nil }
        await finDeEvento("a 0.2")
        let documento = m.documento, estrellas = marcas()[0]
        // Uno puesto aquí: el inspector no siempre enseña uno donde escribir.
        let campo = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 20))
        w.contentView?.addSubview(campo)
        exige(w.makeFirstResponder(campo) && w.firstResponder is NSTextView, "elegir: no hay un campo donde teclear")
        tecla("5", 23, w)
        tecla("x", 7, w)
        exige(marcas()[0] == estrellas && campo.currentEditor()?.string == "5x", "elegir: teclear en un campo dejó \(marcas()[0]) y «\(campo.currentEditor()?.string ?? "-")»")
        w.makeFirstResponder(nil)
        campo.removeFromSuperview()
        await finDeEvento("fuera del campo")
        if m.documento != documento { m.confirmar(documento, desde: m.documento, nombre: "Volver") }
        m.herramientaRecorte = true
        _ = await esperar(tope: 5) { m.vistaRecorte != nil }
        tecla("x", 7, w)
        exige(marcas()[0] == estrellas, "elegir: X con el recorte abierto dejó \(marcas()[0])")
        m.herramientaRecorte = false
        await finDeEvento("sin recorte")

        // M4 y M5: por el menú, sólo las buenas; →, ⌘A y Studio van con lo que se ve.
        exige(elegirEnMenus([menu, "Ver sólo", "Buenas"]), "elegir: «Ver sólo ▸ Buenas» no está o no se puede usar")
        _ = await esperar(tope: 5) { m.filtro.activo }
        exige(m.ordenVisible.map(\.id) == Array(ids.prefix(2)) && m.recuentoVisible == "2 de \(m.fotos.count)", "elegir: con el filtro se ven \(m.ordenVisible.map(\.id)), «\(m.recuentoVisible)»")
        m.moverSeleccion(1)
        await esperarActiva(ids[1], "→ con el filtro")
        m.moverSeleccion(1)
        await finDeEvento("→ en la última que se ve")
        exige(m.seleccion == ids[1], "elegir: → pasó a una que no se ve")
        m.elegirTodas()
        exige(m.elegidas == Set(ids.prefix(2)), "elegir: ⌘A con el filtro eligió \(m.elegidas)")
        m.espacio = .studio
        await miniaturasAlDia("elegir", m, solo: Set(ids))
        await capturar("78_elegir_studio")
        m.espacio = .darkroom
        await finDeEvento("Darkroom con filtro")
        await capturar("78_elegir_filtro_darkroom")
        // Quitarle la marca la oculta: se va a la que queda, una vez.
        tecla("u", 32, w)
        await esperarActiva(ids[0], "al ocultarse la activa")
        exige(m.elegidas == [ids[0]] && marcas()[1].marca == .ninguna, "elegir: al ocultarse, elegidas \(m.elegidas) y \(marcas())")
        // Volver a importar una que el filtro oculta lo quita: nada llega sin verse.
        await m.importar([URL(fileURLWithPath: tres[2].path)])
        exige(!m.filtro.activo && m.seleccion == ids[2], "elegir: al importar una oculta el filtro sigue: \(m.filtro)")
        paso("elegir_t078", ["marcas": marcas().map(\.frase), "menu": menu])
    }
}
