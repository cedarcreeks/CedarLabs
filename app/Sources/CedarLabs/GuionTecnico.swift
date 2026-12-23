import AppKit
import CedarKit

extension Guion {
    /// Un negativo color con su borde sin exponer y una escena de cuadros grises (0.6, DT086): los de en medio, de una luz azulada
    /// que la medida de siempre reparte mal.
    private func escribirNegativoConBorde(_ url: URL) throws -> Bool {
        let (w, h, borde) = (900, 600, 50)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 3,
                                         hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let px = rep.bitmapData else { return false }
        let (base, paso) = ([0.80, 0.29, 0.125], [0.82, 1.0, 1.15])
        for y in 0..<h {
            for x in 0..<w {
                let fuera = x < borde || y < borde || x >= w - borde || y >= h - borde
                let i = ((x - borde) / 100 * 5 + (y - borde) / 100 * 11) % 40
                let d: Double = fuera ? 0 : 0.18 + 1.2 * Double(i) / 39
                for c in 0..<3 {
                    let luz: Double = base[c] * pow(10, -d * paso[c])
                    px[y * rep.bytesPerRow + x * 3 + c] = UInt8(255 * pow(luz, 1 / 2.2))
                }
            }
        }
        try rep.tiffRepresentation?.write(to: url)
        return true
    }

    /// Varias a la vez: corrige las que lo piden, deja las demás, lo dice, y se deshace todo junto. Una que seguía a su carrete
    /// pasa a tener la suya; una que cambia mientras tanto no se pisa; cancelar no cambia ninguna.
    private func enLote(_ m: Modelo, _ una: Foto, _ url: URL) async {
        var copias: [URL] = []
        do {
            for n in ["negativo_con_borde_2.tif", "negativo_con_borde_3.tif", "negativo_sin_base.tif"] {
                let u = url.deletingLastPathComponent().appendingPathComponent(n)
                if n.contains("sin_base"), let t = NSBitmapImageRep(data: try Data(contentsOf: url)),
                   let dentro = t.cgImage?.cropping(to: CGRect(x: 100, y: 100, width: 700, height: 400)) {
                    try NSBitmapImageRep(cgImage: dentro).tiffRepresentation?.write(to: u)
                } else { try Data(contentsOf: url).write(to: u) }
                copias.append(u)
            }
        } catch { return exige(false, "\(error)") }
        await m.importar(copias)
        func foto(_ n: String) -> Foto? { m.fotos.first { $0.nombre == n } }
        guard let dos = foto("negativo_con_borde_2.tif"), let tres = foto("negativo_con_borde_3.tif"), let sin = foto("negativo_sin_base.tif"),
              let digital = m.fotos.first(where: { $0.nombre.hasPrefix("srgb") }), let b = m.biblioteca,
              case let .proceso2(negativo)? = try? m.documentoDe(una.id) else { return exige(false, "no están las fotos del lote") }
        let doc = { (id: Int64) -> Documento? in try? m.documentoDe(id) }
        do {
            // Cada una con su medida, como si la persona hubiera dicho el material en cada una.
            for f in [dos, tres] { try b.guardar(Documento.proceso2(negativo), foto: f.id) }
            let s = try SesionMotor(ruta: sin.path)
            if case let .proceso2(r)? = doc(sin.id) { try b.guardar(Documento.proceso2(try s.medirNegativo(try r.conMaterial("negative_colour"))), foto: sin.id) }
            // La tercera sigue la interpretación de un carrete que la comparte; la segunda va delante en él, y no la sigue.
            let c = try b.crearCarrete(DatosCarrete(name: "Técnico")).id
            _ = try b.colocar(foto: dos.id, carrete: c, numero: 1)
            _ = try b.colocar(foto: tres.id, carrete: c, numero: 2)
            _ = try b.compartirInterpretacion(carrete: c, de: negativo)
            if let v = try b.versiones(foto: tres.id).first(where: \.current) { _ = try b.seguirCarrete(version: v.id, true) }
        } catch { return exige(false, "no se pudo preparar el lote: \(error)") }
        m.recargarBiblioteca()
        m.rehacerMiniaturas([dos.id, tres.id, sin.id])
        let fotos = [una, dos, tres, sin, digital]
        let antes = fotos.map { doc($0.id) }
        await m.seleccionar(una.id)
        m.elegidas = Set(fotos.map(\.id))
        exige(m.puedeCorregirElegidas && m.tituloCorregirElegidas.contains("5 elegidas"), "no se ofrece corregir las 5: \(m.tituloCorregirElegidas)")
        // Cancelar: ninguna cambia.
        m.corregirElegidasComoLaboratorio()
        exige(m.tecnicoEnLote?.total == 5 && !m.puedeCorregirElegidas, "el lote no empezó, o se podría empezar otro")
        m.cancelarTecnicoEnLote()
        exige(await esperar(tope: 10) { m.tecnicoEnLote == nil } != nil && fotos.map { doc($0.id) } == antes && m.ultimoTecnicoEnLote == nil,
              "cancelar el lote cambió alguna foto, o no paró")
        // Entero, por el menú, con la segunda cambiada mientras se mira.
        let ruta = ["Edición", m.tituloCorregirElegidas]
        _ = await esperar(tope: 3) { self.activaEnMenus(ruta) == true }
        let menu = elegirEnMenus(ruta)
        exige(menu, "«\(ruta[1])» no está en el menú o está apagada")
        // La segunda se mira la primera: se cambia después de mirarla y antes de que se guarde nada.
        exige(await esperar(tope: 10) { (m.tecnicoEnLote?.miradas ?? 9) >= 1 } != nil && (1..<5).contains(m.tecnicoEnLote?.miradas ?? 9),
              "la prueba no llegó a tiempo de cambiar la foto")
        if case let .proceso2(d)? = doc(dos.id), let otro = try? d.fijando("light.exposure", 0.3) { try? b.guardar(Documento.proceso2(otro), foto: dos.id) }
        let cambiada = doc(dos.id)
        m.rehacerMiniaturas([dos.id])
        await capturar("20c_tecnico_lote")
        exige(await esperar(tope: 20) { m.tecnicoEnLote == nil } != nil, "el lote no acabó")
        guard let i = m.ultimoTecnicoEnLote else { return exige(false, "el lote no dejó informe (aviso: \(m.aviso ?? "-"))") }
        exige(i.corregidas == [una.nombre, tres.nombre] || i.corregidas == [tres.nombre, una.nombre], "corregidas: \(i.corregidas)")
        exige(i.cambiadas == [dos.nombre] && doc(dos.id) == cambiada, "pisó una que cambió mientras tanto: \(i.cambiadas)")
        exige(i.otroMaterial == [digital.nombre] && i.fallos.count == 1 && i.fallos.first?.value == [sin.nombre], "las demás: \(i)")
        exige(i.excepciones == [tres.nombre] && m.siguen[tres.id] == false, "la del carrete: \(i.excepciones), sigue \(m.siguen[tres.id] ?? true)")
        exige(m.aviso == i.texto && !i.texto.contains("documento de edición"), "el aviso no es el informe, o habla del motor: \(m.aviso ?? "-")")
        await cerrarAviso(m)
        let copia = (try? SesionMotor(ruta: una.path).copiaDeLaboratorio(negativo)).map { Documento.proceso2($0) }
        exige(copia != nil && doc(una.id) == copia && m.documento == copia && doc(tres.id) == copia, "el lote no deja lo mismo que una a una")
        exige(doc(sin.id) == antes[3] && doc(digital.id) == antes[4], "cambió una que no tocaba")
        await miniaturasAlDia("corregir varias", m)
        // Otra vez en las dos ya corregidas: salen bien, y no hay nada que guardar ni que deshacer.
        m.elegidas = [una.id, tres.id]
        m.corregirElegidasComoLaboratorio()
        exige(await esperar(tope: 20) { m.tecnicoEnLote == nil } != nil, "el segundo lote no acabó")
        exige(m.ultimoTecnicoEnLote.map { $0.corregidas.isEmpty && Set($0.bien) == [una.nombre, tres.nombre] } == true && doc(una.id) == copia
              && doc(tres.id) == copia, "repetirlo no las deja como están: \(String(describing: m.ultimoTecnicoEnLote))")
        await cerrarAviso(m)
        exige(m.undoManager?.undoActionName == "Corregir como un laboratorio", "el paso del lote se llama \(m.undoManager?.undoActionName ?? "-")")
        m.undoManager?.undo()
        exige(doc(una.id) == antes[0] && doc(tres.id) == antes[2] && m.documento == antes[0], "deshacer no devuelve las del lote")
        await finDeEvento("deshacer el lote")
        m.elegidas = [una.id]
        paso("tecnico_en_lote", ["por_el_menu": menu, "aviso": i.texto])
    }

    /// El técnico de laboratorio, como lo ve la persona: el juicio sale solo al decir que es un negativo, no toca nada, la
    /// propuesta se acepta con su botón y se deshace, y no se queda el de otra foto.
    func tecnicoDT086(_ m: Modelo) async {
        let url = dir.appendingPathComponent("negativo_con_borde.tif")
        do { exige(try escribirNegativoConBorde(url), "no se pudo hacer el negativo de prueba") } catch { return exige(false, "\(error)") }
        await m.importar([url])
        guard let foto = m.fotos.first(where: { $0.nombre == "negativo_con_borde.tif" }), m.seleccion == foto.id else {
            return exige(false, "el negativo con borde no se importó (aviso: \(m.aviso ?? "-"))")
        }
        m.espacio = .darkroom
        m.zoom(.ajustar)
        _ = await esperar { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar { m.revelado?.material == "digital" }
        try? await Task.sleep(for: .milliseconds(600))
        exige(m.tecnico == nil, "se juzga una foto digital")
        exige(await elegirEnMenu("Digital", "Negativo color (C-41)"), "el menú del material no ofrece el negativo color")
        _ = await esperar { !m.midiendo && m.revelado?.eleccionesNegativo?.preset != nil }
        await finDeEvento("material DT086")
        guard let inicial = m.revelado, let w = ventanaApp else { return exige(false, "sin revelado o sin ventana") }
        // Al día: el juicio del documento de ahora.
        let alDia = { m.tecnico != nil && m.tecnico?.documento == m.revelado }
        let t0 = CFAbsoluteTimeGetCurrent()
        exige(await esperar(tope: 10, alDia) != nil, "el negativo no se juzgó solo")
        let juicioMs = (CFAbsoluteTimeGetCurrent() - t0) * 1000
        guard let t = m.tecnico, case .success(let j) = t.juicio else { return exige(false, "el juicio falló: \(String(describing: m.tecnico?.juicio))") }
        exige(j.propone && t.vista != nil && !j.hallazgos.isEmpty, "no se propone nada: \(j)")
        exige(m.revelado == inicial, "juzgar cambió el documento")
        await capturar("20_tecnico_propuesta")
        let antes = bytes(m.editada)
        let boton = pulsar("Corregir como un laboratorio", en: w) { m.corregirComoLaboratorio() }
        let delMotor = try? m.revelador?.sesion.copiaDeLaboratorio(inicial)
        exige(delMotor != nil && delMotor != inicial && m.revelado == delMotor, "la corrección no es la copia del motor")
        await finDeEvento("corregir DT086")
        exige(m.undoManager?.undoActionName == "Corregir como un laboratorio", "el paso de deshacer se llama \(m.undoManager?.undoActionName ?? "-")")
        exige(await esperar { m.editada != nil && bytes(m.editada) != antes } != nil, "corregir no cambió la foto")
        exige(await esperar(tope: 10, alDia) != nil && m.tecnico?.propuesta == nil && m.tecnico?.vista == nil, "tras corregir se vuelve a proponer")
        let guardado = (try? BibliotecaMotor(ruta: biblioteca).documento(foto: foto.id)) ?? nil
        exige(guardado == m.documento, "la corrección no quedó en la biblioteca")
        await capturar("20b_tecnico_corregida")
        m.undoManager?.undo()
        exige(m.revelado == inicial, "deshacer no vuelve al negativo sin corregir")
        exige(await esperar(tope: 10, alDia) != nil && m.tecnico?.propuesta == delMotor, "al deshacer no se vuelve a proponer")
        // Un botón que se pulsa con un juicio viejo no hace nada: sería la copia de otro documento.
        let viejo = m.tecnico
        guard let avanzado = try? inicial.conAvanzado(true) else { return exige(false, "no se pudo pasar a Avanzada") }
        m.confirmar(.proceso2(avanzado), desde: m.documento, nombre: "Avanzada")
        m.tecnico = viejo
        m.corregirComoLaboratorio()
        exige(m.revelado == avanzado, "se aplicó una propuesta de otro documento")
        await finDeEvento("avanzada DT086")
        exige(await esperar(tope: 10, alDia) != nil, "el documento nuevo no se juzgó")
        m.undoManager?.undo()
        // Al cambiar de foto no se queda el juicio de ésta.
        if let otra = m.fotos.first(where: { $0.id != foto.id && $0.nombre.hasPrefix("srgb") }) {
            await m.seleccionar(otra.id)
            exige(m.tecnico == nil, "la foto siguiente enseña el juicio de la anterior")
            await m.seleccionar(foto.id)
            exige(await esperar(tope: 10, alDia) != nil && m.revelado == inicial, "al volver no se juzga")
        } else { exige(false, "no está la otra foto") }
        await enLote(m, foto, url)
        await miniaturasAlDia("tecnico_dt086", m)
        paso("tecnico_dt086", ["juicio_ms": juicioMs, "por_su_boton": boton, "hallazgos": j.hallazgos.map(\.titulo)])
    }
}
