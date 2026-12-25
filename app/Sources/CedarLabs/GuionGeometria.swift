import AppKit
import CedarKit
import Foundation

/// El ensayo de la geometría (I13.5, G4, DT048), aparte de `Guion.swift` (por lo que tarda en compilar una función `async`
/// grande, T031): cada parte, su función.
extension Guion {
    /// I13.5, G4: la geometría conducida como la persona. Con la herramienta de recorte abierta, la de enderezar: doble clic
    /// en el visor es «Auto» (el −3,25° que Lightcraft halla en la p3); una línea arrastrada a lo largo de un «horizonte» a
    /// 8° endereza −8° y cierra la herramienta; con ⌘, otra línea endereza sin abrirla. Después, «Geometría»: la perspectiva
    /// en vertical deja su modo y la nota de lo que hizo en su lugar (la misma que da el motor aparte); «Restringir al
    /// recorte» y el deslizador «Girar» encogen el recorte. Cada cosa es un paso de deshacer; al acabar, se deshace todo.
    func geometriaG4(_ m: Modelo, _ p3: Foto) async {
        let tg = Date()
        m.espacio = .darkroom
        m.comparar = false
        m.verAntes = false
        await m.seleccionar(p3.id)
        // Y el lienzo del visor: `seleccionar` quita el revelador (el Darkroom deja de enseñar el visor) y SwiftUI lo vuelve a
        // montar en su siguiente pasada, que puede llegar después de la vista (20-dic: una pasada de cinco, «sin lienzo»).
        _ = await esperar { m.editada != nil && self.lienzo() != nil }
        guard let w = ventanaApp, m.revelado != nil, m.info != nil, lienzo() != nil else {
            exige(false, "G4: sin ventana, sin lienzo o la p3 no es de 0.2 (lienzo \(lienzo() != nil))")
            return
        }
        let antes = m.documento
        w.makeKeyAndOrderFront(nil)
        _ = w.makeFirstResponder(nil)
        var pasos = 0
        pasos += await autoConDobleClicG4(m)
        pasos += await lineaG4(m, grados: 8, conComando: false)
        pasos += await lineaG4(m, grados: -5, conComando: true)
        await capturar("10_enderezar")
        tecla("\r", 36, w)
        exige(await esperar(tope: 5) { !m.herramientaRecorte } != nil, "G4: Intro no cerró la herramienta")
        pasos += await perspectivaG4(m)
        pasos += await restringirYGirarG4(m)
        pasos += await distorsionT034(m)
        await marcaConGeometriaG5(m)
        for k in 0..<pasos {
            undo?.undo()
            await finDeEvento("deshacer G4 \(k)")
        }
        exige(m.documento == antes, "G4: deshacer los \(pasos) pasos no devolvió el documento de antes")
        paso("geometria_g4", ["segundos": Date().timeIntervalSince(tg), "pasos": pasos])
    }

    /// Doble clic en el visor con la herramienta de enderezar: «Auto». El documento tiene que ser el que da el motor aparte
    /// con el mismo documento de partida, y su ángulo, el −3,25° del oráculo de Lightcraft para la p3.
    private func autoConDobleClicG4(_ m: Modelo) async -> Int {
        guard let s = m.sesionMotor, let r = m.revelado else {
            exige(false, "G4 auto: sin sesión o revelado")
            return 0
        }
        let esperado = try? s.autoEnderezar(r)
        // Con la herramienta de recorte cerrada, el botón «Enderezar» abre las dos.
        m.alternarHerramientaEnderezar(true)
        exige(m.herramientaRecorte && m.herramientaEnderezar, "G4: el botón «Enderezar» no dejó abiertas la herramienta de recorte y la de enderezar")
        // Y la capa del recorte en el lienzo: SwiftUI la pone en su siguiente pasada, y un clic antes va al visor sin herramienta
        // (20-dic, tras reiniciar el Mac: tres pasadas seguidas así; antes llegaba a tiempo).
        let lista = await esperar(tope: 5) {
            m.vistaRecorte != nil && Guion.formaG4(m.editada) == Guion.formaG4Entera(m) && self.lienzo()?.recorte != nil
        } != nil
        // El lienzo de ahora: al cambiar de foto SwiftUI lo hace de nuevo, y el de antes de esperar puede ser ya otro (23-dic).
        guard let l = lienzo() else {
            exige(false, "G4 auto: sin lienzo")
            return 0
        }
        exige(lista, "G4: antes del doble clic, la vista sin recortar no llegó (vista del recorte \(m.vistaRecorte != nil), forma \(Guion.formaG4(m.editada)) frente a \(Guion.formaG4Entera(m)), capa en el lienzo \(l.recorte != nil), app activa \(NSApp.isActive), ventana a la vista \(l.window?.occlusionState.contains(.visible) ?? false), encima: \(l.window.map { VigiaVentana.encima(de: $0) } ?? "-"))")
        let capa = l.recorte != nil
        if let e = dobleClicEnVisor(CGPoint(x: l.bounds.midX, y: l.bounds.midY)) {
            exige(false, "G4 auto: \(e)")
            return 0
        }
        let hecho = await esperar(tope: 10) { !m.analizandoGeometria && m.revelado != r } != nil
        await finDeEvento("auto G4")
        exige(hecho, "G4: el doble clic con la herramienta de enderezar no hizo «Auto» (capa del recorte en el lienzo: \(capa), analizando: \(m.analizandoGeometria), aviso: \(m.aviso ?? "-"))")
        exige(m.revelado == esperado?.documento, "G4: el «Auto» del visor no es el del motor")
        let a = m.vistaRecorte?.angulo ?? .nan
        exige(a == -3.25, "G4: el «Auto» de la p3 dejó \(a)°, no los −3,25° de Lightcraft")
        exige(!m.herramientaEnderezar, "G4: tras el «Auto», la herramienta de enderezar sigue abierta")
        exige(m.undoManager?.undoActionName == "Enderezar automáticamente", "G4: el paso se llama «\(m.undoManager?.undoActionName ?? "")»")
        return hecho ? 1 : 0
    }

    /// Una línea de nivel arrastrada en el visor, a `grados` (en pantalla, y hacia abajo): con la herramienta de enderezar
    /// abierta, o con ⌘ (y entonces no se abre ni se cierra). El ángulo tiene que ser el de la línea, contado aquí con sus
    /// puntos (`straighten_angle` de Lightcraft), y un paso de deshacer «Enderezar».
    private func lineaG4(_ m: Modelo, grados: Double, conComando: Bool) async -> Int {
        guard let l = lienzo(), let v0 = m.vistaRecorte else {
            exige(false, "G4 línea: sin lienzo o sin vista")
            return 0
        }
        m.alternarHerramientaEnderezar(!conComando)
        let b = l.bounds
        let a = CGPoint(x: b.minX + 0.25 * b.width, y: b.midY)
        let fin = CGPoint(x: b.minX + 0.75 * b.width, y: b.midY + 0.5 * b.width * tan(grados * .pi / 180))
        var puntos: [CGPoint] = []
        for k in 0...4 {
            let f = CGFloat(k) / 4
            puntos.append(CGPoint(x: a.x + (fin.x - a.x) * f, y: a.y + (fin.y - a.y) * f))
        }
        if let e = arrastrarEnVisor(puntos, flags: conComando ? [.command] : []) {
            exige(false, "G4 línea a \(grados)°: \(e)")
            return 0
        }
        await finDeEvento("línea G4 \(grados)")
        let medidos = atan2(Double(fin.y - a.y), Double(fin.x - a.x)) * 180 / .pi
        let esperado = GiroRecorte.conLinea(grados: medidos, volteo: v0.volteo)
        let angulo = m.vistaRecorte?.angulo ?? .nan
        exige(abs(esperado + grados) < 0.011, "G4: una línea a \(grados)° pide \(esperado)°, no \(-grados)°")
        exige(angulo == esperado, "G4: la línea a \(grados)° (\(conComando ? "con ⌘" : "con la herramienta")) dejó \(angulo)°, no \(esperado)°")
        exige(!m.herramientaEnderezar, "G4: tras la línea a \(grados)°, la herramienta de enderezar sigue abierta")
        exige(m.lineaEnderezar == nil, "G4: la línea se quedó dibujada al soltar")
        exige(m.undoManager?.undoActionName == "Enderezar", "G4: el paso se llama «\(m.undoManager?.undoActionName ?? "")»")
        return angulo == v0.angulo ? 0 : 1
    }

    /// La perspectiva en vertical: el modo queda en el documento, y la nota (en la p3, las líneas se juntan dentro de la
    /// foto, así que nivela) es la que da el motor aparte, en español.
    private func perspectivaG4(_ m: Modelo) async -> Int {
        guard let s = m.sesionMotor, let r = m.revelado else {
            exige(false, "G4 perspectiva: sin sesión o revelado")
            return 0
        }
        let esperado = try? s.perspectiva(r, modo: "vertical")
        m.corregirPerspectiva("vertical", nombre: "Vertical")
        let hecho = await esperar(tope: 10) { !m.analizandoGeometria && m.vistaRecorte?.perspectiva == "vertical" } != nil
        await finDeEvento("perspectiva G4")
        exige(hecho, "G4: la perspectiva en vertical no quedó en el documento")
        exige(m.revelado == esperado?.documento, "G4: la perspectiva de la app no es la del motor")
        let nota = m.notaPerspectivaVisible
        exige(nota != nil && nota == esperado?.nota && nota?.hasPrefix("Sin corrección vertical:") == true,
              "G4: la nota de la perspectiva es «\(nota ?? "ninguna")», no «\(esperado?.nota ?? "ninguna")»")
        return hecho ? 1 : 0
    }

    /// «Restringir al recorte» y el deslizador «Girar» de «Geometría», como los mueve la persona (previsualizar al arrastrar,
    /// confirmar al soltar): el recorte entero se encoge hasta caber en la foto girada, y el valor queda en el documento.
    private func restringirYGirarG4(_ m: Modelo) async -> Int {
        m.restringirAlRecorte(true)
        await finDeEvento("restringir G4")
        exige(m.vistaRecorte?.restringir == true, "G4: «Restringir al recorte» no quedó en el documento")
        guard let c = m.secciones.first(where: { $0.id == "geometria" })?.controles.first(where: { $0.id == "geometry.rotate" }),
              let r0 = m.vistaRecorte?.rect else {
            exige(false, "G4: el inspector no enseña «Geometría» con «Girar»")
            return 1
        }
        let anterior = m.documento
        let esperado = try? m.info.flatMap { i in
            try m.revelado?.recortando("develop.set", try Modelo.json(["control": c.id, "value": 6.5]), ancho: i.width, alto: i.height)
        }
        for v in [2.0, 4.5, 6.5] { m.previsualizar(c, enseñado: v) }
        m.confirmar(c, desde: anterior)
        await finDeEvento("girar G4")
        exige(esperado != nil && m.revelado == esperado, "G4: «Girar» con «Restringir» no es la orden del recorte del motor con 6,5 desde el documento de partida")
        let r1 = m.vistaRecorte?.rect ?? []
        exige(m.valorDocumento("geometry.rotate") == 6.5, "G4: «Girar» no quedó a 6,5")
        exige(r1.count == 4 && r1[2] - r1[0] < r0[2] - r0[0] - 0.01, "G4: con «Restringir», girar la foto no encogió el recorte: \(r0) → \(r1)")
        exige(m.undoManager?.undoActionName == c.nombre, "G4: el paso de «Girar» se llama «\(m.undoManager?.undoActionName ?? "")»")
        return 2
    }

    /// T034: con «Restringir», la «Distorsión» de «Óptica» también reencaja el recorte, como en Lightcraft: va por la frontera
    /// del recorte (no por `edit_set`), y el documento tiene que ser el que da el motor aparte con la misma orden.
    private func distorsionT034(_ m: Modelo) async -> Int {
        guard let c = m.secciones.first(where: { $0.id == "optica" })?.controles.first(where: { $0.id == "optics.distortion" }),
              let r = m.revelado, let i = m.info, let r0 = m.vistaRecorte?.rect else {
            exige(false, "T034: el inspector no enseña «Óptica» con «Distorsión»")
            return 0
        }
        // Al soltar, Lightcraft vuelve al documento de partida y fija el valor final de una vez (`end_interaction`): el recorte
        // restringido se reencaja desde el de partida, no desde la última vista previa (que sale de otra cadena de reencajes).
        let esperado = try? r.recortando("develop.set", try Modelo.json(["control": c.id, "value": -30.0]), ancho: i.width, alto: i.height)
        let anterior = m.documento
        for v in [-10.0, -20.0, -30.0] { m.previsualizar(c, enseñado: v) }
        m.confirmar(c, desde: anterior)
        await finDeEvento("distorsión T034")
        let r1 = m.vistaRecorte?.rect ?? []
        exige(m.valorDocumento("optics.distortion") == -30, "T034: «Distorsión» no quedó a −30")
        exige(esperado != nil && m.revelado == esperado, "T034: la «Distorsión» del inspector no es la orden del recorte del motor")
        exige(r1.count == 4 && r1 != r0, "T034: con «Restringir», la «Distorsión» no reencajó el recorte: \(r0) → \(r1)")
        exige(m.undoManager?.undoActionName == c.nombre, "T034: el paso de «Distorsión» se llama «\(m.undoManager?.undoActionName ?? "")»")
        return 1
    }

    /// G5: con la foto girada, restringida y con distorsión, la marca de recorte (`J`) es la del motor bit a bit, marca algo
    /// y no avisa (hasta G5, con geometría era un error y la vista no cambiaba).
    private func marcaConGeometriaG5(_ m: Modelo) async {
        let doc = m.documento
        let conMarca = await m.revelarAparte(doc, marcaRecorte: true), sinMarca = await m.revelarAparte(doc)
        exige(conMarca != nil && bytes(conMarca) != bytes(sinMarca), "G5: con geometría, la marca del motor no marca nada")
        await cerrarAviso(m)
        m.marcaRecorte = true
        let marcada = await esperar { bytes(m.editada) == bytes(conMarca) } != nil
        exige(marcada && m.aviso == nil, "G5: con geometría, la vista con la marca no es la del motor (aviso: \(m.aviso ?? "-"))")
        await capturar("11_marca_geometria")
        m.marcaRecorte = false
        exige(await esperar { bytes(m.editada) == bytes(sinMarca) } != nil, "G5: quitar la marca no vuelve a la vista sin ella")
        paso("marca_g5", ["igual_al_motor": marcada])
    }

    /// La forma (ancho ÷ alto) de una imagen, redondeada a centésimas; −1 sin imagen.
    static func formaG4(_ i: CGImage?) -> Double {
        guard let i, i.height > 0 else { return -1 }
        return (Double(i.width) / Double(i.height) * 100).rounded() / 100
    }

    /// La forma de la foto entera sin recortar (la vista de la herramienta abierta), redondeada igual.
    static func formaG4Entera(_ m: Modelo) -> Double {
        guard let t = m.vistaRecorte?.tamano, t.count == 2, t[1] > 0 else { return -2 }
        return (t[0] / t[1] * 100).rounded() / 100
    }

    /// Un doble clic de verdad en el visor, en `p` del lienzo: dos pulsaciones, la segunda con dos clics.
    private func dobleClicEnVisor(_ p: CGPoint) -> String? {
        guard let w = ventanaApp, let l = lienzo() else { return "sin ventana o sin lienzo" }
        if let encima = w.contentView?.hitTest(l.convert(p, to: nil)), encima !== l { return "encima del lienzo está \(type(of: encima))" }
        for (tipo, clics) in [(NSEvent.EventType.leftMouseDown, 1), (.leftMouseUp, 1), (.leftMouseDown, 2), (.leftMouseUp, 2)] {
            guard let e = NSEvent.mouseEvent(with: tipo, location: l.convert(p, to: nil), modifierFlags: [],
                                             timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber,
                                             context: nil, eventNumber: 0, clickCount: clics, pressure: tipo == .leftMouseUp ? 0 : 1)
            else { return "sin evento" }
            w.sendEvent(e)
        }
        return nil
    }
}
