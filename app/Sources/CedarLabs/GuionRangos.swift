import AppKit
import CedarKit

/// T069, M5: los rangos de luminancia y de color con el cuentagotas, sobre una foto enderezada. El criterio, en
/// `docs/PENDIENTES.md`. Que la cobertura es la que toca lo juzga el motor (`tests/mascaras_rangos.rs`).
extension Guion {
    func rangosT069(_ m: Modelo, digital: Foto) async {
        if m.seleccion != digital.id { await m.seleccionar(digital.id) }
        if m.revelado == nil { m.pasarARevelado02() }
        _ = await esperar(tope: 5) { m.seleccion == digital.id && m.editada != nil && m.revelado != nil && !m.secciones.isEmpty }
        guard let w = ventanaApp, m.revelado != nil else { exige(false, "T069, rangos: sin ventana o sin revelado de 0.2"); return }
        var r: [String: Any] = [:]
        func anota(_ clave: String, _ bien: Bool, _ detalle: @autoclosure () -> String) {
            r[clave] = bien
            exige(bien, "T069, rangos, \(clave): \(detalle())")
        }
        let (desplegadas, partida) = (m.desplegadas, m.documento)
        m.elegirControl(nil)
        (m.verAntes, m.comparar) = (false, false)
        m.ordenRecorte("crop.straighten", ["angle": 5], nombre: "T069, ángulo")
        m.desplegadas = [Modelo.seccionMascaras]
        m.zoom(.ajustar)
        await finDeEvento("T069, rangos, encuadre")
        _ = await esperar(tope: 5) { m.editada != nil && (self.lienzo()?.bounds.width ?? 0) > 0 }
        try? await Task.sleep(for: .milliseconds(500))
        guard let l = lienzo() else { exige(false, "T069, rangos: sin lienzo"); return }
        let encuadrada = m.documento
        guard let foto = bytes(await m.revelarAparte(encuadrada)) else { exige(false, "T069, rangos: sin la foto de partida"); return }
        func en(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x * l.bounds.width, y: y * l.bounds.height) }
        /// Cuánto cambia un punto de la vista respecto a la foto sin máscara, en niveles.
        func rojo(_ p: CGPoint) -> Int {
            guard let img = m.editada, let d = bytes(img), d.count == foto.count else { return -1 }
            let (x, y) = (Int(p.x / l.bounds.width * Double(img.width)), Int(p.y / l.bounds.height * Double(img.height)))
            let k = min(max(y, 0), img.height - 1) * img.bytesPerRow + min(max(x, 0), img.width - 1) * 4
            return (0..<4).map { abs(Int(d[k + $0]) - Int(foto[k + $0])) }.max() ?? 0
        }
        func pincha(_ clave: String, _ puntos: [CGPoint], _ flags: NSEvent.ModifierFlags = [], nombre: String) async {
            if let e = arrastrarEnVisor(puntos, flags: flags) { exige(false, "T069, rangos, \(clave): \(e)") }
            await finDeEvento("T069, rangos, \(clave)")
            anota("\(clave)_paso", undo?.undoActionName == nombre && m.gestoMascara == nil, "«\(undo?.undoActionName ?? "-")», no «\(nombre)»")
        }
        func valor(_ k: Int, _ campo: String) -> Double { m.valorDocumento(Mascara.prefijoRango + "\(k).\(campo)") ?? -1 }

        // Un color: arrastrar enseña el de debajo del puntero, y al soltar queda el último, en un paso.
        m.dibujarMascara("colorRange")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        let (verde, magenta) = (en(0.12, 0.85), en(0.93, 0.12))
        await pincha("color", [en(0.5, 0.5), en(0.3, 0.7), verde], nombre: "Añadir máscara")
        let id = m.mascaraElegida
        anota("color", m.mascaras.map(\.nombre) == ["Color 1"] && m.mascara?.partes.first?.rango?.muestras == 1 && m.pinchando && m.parteRango == 0,
              "\(m.mascaras.map(\.nombre)), \(m.mascara?.partes.first?.rango?.muestras ?? -1) colores, en la mano \(m.pinchando)")
        anota("en_rojo", await esperar(tope: 5) { rojo(verde) > 20 && rojo(magenta) == 0 } != nil, "\(rojo(verde)) en el verde y \(rojo(magenta)) en el magenta")
        await capturar("11_mascara_color")

        // ⇧ añade otro, y sin ella se empieza de nuevo; el sexto se dice y no cambia nada.
        await pincha("otro_color", [magenta, magenta], .shift, nombre: "Elegir el color")
        anota("otro_color", await esperar(tope: 5) { rojo(verde) > 20 && rojo(magenta) > 20 } != nil && m.mascara?.partes.first?.rango?.muestras == 2,
              "\(rojo(verde)) y \(rojo(magenta)), \(m.mascara?.partes.first?.rango?.muestras ?? -1) colores")
        for (i, x) in [0.3, 0.5, 0.7].enumerated() { await pincha("mas_\(i)", [en(x, 0.5), en(x, 0.5)], .shift, nombre: "Elegir el color") }
        let (cinco, aviso) = (m.documento, m.aviso)
        m.aviso = nil
        _ = arrastrarEnVisor([en(0.6, 0.3), en(0.6, 0.3)], flags: .shift)
        await finDeEvento("T069, rangos, el sexto")
        anota("el_sexto", m.documento == cinco && m.aviso?.contains("5 colores") == true && m.gestoMascara == nil, "aviso «\(m.aviso ?? "-")»")
        m.aviso = aviso
        await pincha("de_nuevo", [verde, verde], nombre: "Elegir el color")
        anota("de_nuevo", m.mascara?.partes.first?.rango?.muestras == 1 && m.mascaraElegida == id, "\(m.mascara?.partes.first?.rango?.muestras ?? -1) colores")

        // La amplitud, con las flechas: se ve en rojo mientras se mueve, y es un paso.
        let amplitud = Mascara.prefijoRango + "0.amplitud"
        anota("a_la_vista", m.ajustablesVisibles.first { m.esDeMascara($0) } == amplitud, "\(m.ajustablesVisibles.filter(m.esDeMascara).prefix(2))")
        let c = Mascara.controlesRango("colorRange", parte: 0)[0], antesDeMover = m.documento
        m.previsualizar(c, enseñado: 90)
        let moviendo = m.mascaraEnRojo == id
        m.confirmar(c, desde: antesDeMover)
        await finDeEvento("T069, rangos, amplitud")
        m.restablecer(c)
        await finDeEvento("T069, rangos, amplitud de partida")
        m.elegirControl(amplitud)
        // Cada pulsación, en su turno: dos en el mismo, y macOS las junta en un paso de deshacer.
        tecla("\u{f703}", 124, w)
        await finDeEvento("T069, rangos, una flecha")
        tecla("\u{f703}", 124, w, .shift)
        await finDeEvento("T069, rangos, flechas")
        anota("flechas", valor(0, "amplitud") == 61 && m.celda(c).valor == 61 && moviendo,
              "amplitud \(valor(0, "amplitud")), en rojo \(moviendo)")
        anota("flechas_paso", undo?.undoActionName == "Color 1: Amplitud", "«\(undo?.undoActionName ?? "-")»")
        m.elegirControl(nil)
        tecla("\u{1b}", 53, w)
        anota("esc", !m.pinchando && m.mascaraElegida == id && m.parteRango == nil, "en la mano \(m.pinchando), elegida \(String(describing: m.mascaraElegida))")

        // Cruzarle un rango de luminancia, y ensancharlo con ⇧. Los extremos no se cruzan, y «Suavidad» no los mueve.
        m.dibujarMascara("luminanceRange", op: "intersect")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        await pincha("cruzar", [verde, verde], nombre: "Cruzar con la máscara")
        let (d1, h1) = (valor(1, "desde"), valor(1, "hasta"))
        anota("cruzar", m.mascaras.count == 1 && m.mascara?.partes.map(\.clase) == ["colorRange", "luminanceRange"] && abs(h1 - d1 - 10) < 0.01 && m.parteRango == 1,
              "\(m.mascara?.partes.map(\.clase) ?? []), de \(d1) a \(h1)")
        await pincha("ensanchar", [en(0.03, 0.05), en(0.03, 0.05)], .shift, nombre: "Elegir el tono")
        anota("ensanchar", valor(1, "hasta") == h1 && valor(1, "desde") < d1 - 5, "de \(valor(1, "desde")) a \(valor(1, "hasta"))")
        // Con sus deslizadores a la vista en el inspector: es lo que se mira en la captura.
        m.elegirControl(Mascara.controlesRango("luminanceRange", parte: 1)[0].id, traer: true)
        try? await Task.sleep(for: .milliseconds(700))
        await capturar("11_mascara_luminancia")
        m.elegirControl(nil)
        let controles = Mascara.controlesRango("luminanceRange", parte: 1), antes = m.documento
        m.previsualizar(controles[0], enseñado: 100)
        m.confirmar(controles[0], desde: antes)
        await finDeEvento("T069, rangos, desde")
        anota("no_se_cruzan", valor(1, "hasta") == h1 && abs(valor(1, "desde") - (h1 - 1)) < 1e-6 && m.celda(controles[0]).valor == valor(1, "desde"),
              "de \(valor(1, "desde")) a \(valor(1, "hasta")), y enseña \(m.celda(controles[0]).valor)")
        m.dibujarMascara(nil)

        // Intro sin pinchar: las altas luces, en una máscara nueva; y sin nada que pinchar, vuelve la que estaba.
        m.dibujarMascara("colorRange")
        tecla("\r", 36, w)
        anota("intro_color", !m.pinchando && m.mascaraElegida == id && m.mascaras.count == 1, "\(m.mascaras.count) máscaras, elegida \(String(describing: m.mascaraElegida))")
        m.dibujarMascara("luminanceRange")
        tecla("\r", 36, w)
        await finDeEvento("T069, rangos, altas luces")
        anota("altas_luces", m.mascaras.map(\.nombre) == ["Color 1", "Luminancia 1"] && m.mascaraElegida != id && valor(0, "desde") == 60 && valor(0, "hasta") == 100,
              "\(m.mascaras.map(\.nombre)), de \(valor(0, "desde")) a \(valor(0, "hasta"))")

        // Deshacer con el cuentagotas en la mano: lo que se pinche después vuelve a ser una máscara nueva, y no un error.
        m.dibujarMascara("colorRange")
        _ = await esperar(tope: 4) { l.mascaras?.dibujo.dibujando == true }
        await pincha("tercera", [magenta, magenta], nombre: "Añadir máscara")
        undo?.undo()
        await finDeEvento("T069, rangos, deshacer con el cuentagotas")
        m.aviso = nil
        await pincha("tras_deshacer", [magenta, magenta], nombre: "Añadir máscara")
        anota("tras_deshacer", m.mascaras.map(\.nombre) == ["Color 1", "Luminancia 1", "Color 2"] && m.pinchando && m.parteRango == 0 && m.aviso == nil,
              "\(m.mascaras.map(\.nombre)), aviso «\(m.aviso ?? "-")»")
        // Quitar una parte lo suelta: las de detrás cambian de sitio.
        m.elegirMascara(id)
        m.dibujarMascara("luminanceRange", parte: 1)
        if let x = m.mascara { m.quitarParte(x, 0) }
        await finDeEvento("T069, rangos, quitar una parte")
        anota("quitar_parte", !m.pinchando && m.mascara?.partes.map(\.clase) == ["luminanceRange"] && m.mascara?.partes.first?.operacion == "add",
              "en la mano \(m.pinchando), \(m.mascara?.partes.map(\.clase) ?? [])")

        var pasos = 0
        while m.documento != encuadrada, pasos < 30, undo?.canUndo == true {
            undo?.undo()
            pasos += 1
            await finDeEvento("T069, rangos, deshacer \(pasos)")
        }
        // seis clics de color que cuentan, cuatro cambios de la amplitud, dos tonos, un extremo, las altas luces, la tercera y quitar una parte
        anota("deshacer", m.documento == encuadrada && pasos == 16, "\(pasos) pasos hasta el documento de antes: \(m.documento == encuadrada)")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        m.desplegadas = desplegadas
        m.elegirMascara(nil)
        await finDeEvento("T069, rangos, fin")
        paso("rangos_t069", r)
    }

    /// El criterio R6: con la foto de 12 MP, 30 pasos de «Desde» en rojo, y 30 de «Exposición» con el rango puesto.
    func fluidezRangosT069(_ m: Modelo) async {
        guard let url = grande, let foto = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else { exige(false, "T069, rangos, fluidez: sin la foto de 12 MP"); return }
        m.espacio = .darkroom
        (m.comparar, m.verAntes, m.marcaRecorte, m.herramientaRecorte, m.herramientaRetocar) = (false, false, false, false, false)
        if m.seleccion != foto.id { await m.seleccionar(foto.id) }
        guard await esperar(tope: 10, { m.revelado != nil && m.editada != nil && !m.secciones.isEmpty }) != nil
        else { exige(false, "T069, rangos, fluidez: la foto de 12 MP no llegó en 0.2"); return }
        let (desplegadas, partida) = (m.desplegadas, m.documento)
        let marco = await aPantallaCompleta(m)
        m.desplegadas = [Modelo.seccionMascaras]
        m.anadirMascara("luminanceRange")
        m.dibujarMascara("colorRange", op: "add")
        _ = await esperar(tope: 4) { self.lienzo()?.mascaras?.dibujo.dibujando == true }
        if let l = lienzo() { _ = arrastrarEnVisor([CGPoint(x: l.bounds.width * 0.4, y: l.bounds.height * 0.4), CGPoint(x: l.bounds.width * 0.4, y: l.bounds.height * 0.4)]) }
        m.dibujarMascara(nil)
        await finDeEvento("T069, rangos, fluidez, los dos rangos")
        exige(m.mascara?.partes.count == 2, "T069, rangos, fluidez: \(m.mascara?.partes.count ?? 0) partes")
        var filas: [String: Any] = [:], lentos: [String] = []
        for (caso, control) in [("desde", Mascara.controlesRango("luminanceRange", parte: 0).first), ("exposicion", m.controlesMascara.first { $0.id == "mascara.exposure" })] {
            guard let c = control else { exige(false, "T069, rangos, fluidez: sin \(caso)"); continue }
            try? await Task.sleep(for: .milliseconds(500))
            var (lat, mot): ([Double], [Double]) = ([], [])
            let antesDelDocumento = m.documento
            for n in 0..<34 {
                let antes = m.editada
                m.previsualizar(c, enseñado: caso == "desde" ? 20 + Double(n) : 0.05 + Double(n) * 0.05)
                guard await esperar(tope: 3, { m.editada !== antes }) != nil, let x = m.ultimaLatencia, let y = m.ultimoMotor else { break }
                if n >= 4 { lat.append(x * 1000); mot.append(y * 1000) }
            }
            let (escala, lado) = (m.ultimaEscala, m.ultimoLado)
            m.confirmar(c, desde: antesDelDocumento)
            await finDeEvento("T069, rangos, fluidez, \(caso)")
            exige(lat.count == 30, "T069, rangos, fluidez, \(caso): sólo \(lat.count) de 30 vistas")
            guard lat.count == 30 else { continue }
            (lat, mot) = (lat.sorted(), mot.sorted())
            let d = { (x: Double) in (x * 10).rounded() / 10 }
            filas[caso] = ["mediana": d(lat[15]), "p95": d(lat[28]), "peor": d(lat[29]), "motor_mediana": d(mot[15]), "motor_p95": d(mot[28]), "escala": Double(escala),
                           "lado": lado, "por": m.ultimaVistaPor]
            if lat[28] > Guion.topeA8 * 1000 { lentos.append("\(caso) \(d(lat[28])) ms") }
        }
        exige(lentos.isEmpty, "T069, rangos, fluidez: pasan de 33 ms por paso: \(lentos.joined(separator: ", "))")
        m.confirmar(partida, desde: m.documento, nombre: "T069")
        m.desplegadas = desplegadas
        m.elegirMascara(nil)
        if let marco { ventanaApp?.setFrame(marco, display: true) }
        await finDeEvento("T069, rangos, fluidez, fin")
        paso("fluidez_rangos_t069", filas)
    }
}
