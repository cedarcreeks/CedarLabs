import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Un gesto sobre una máscara en la foto: cada paso se calcula desde el documento de antes.
struct GestoEnMascara {
    /// Lo que se arrastra; ninguno al pintar con el pincel, que lleva sus puntos en `trazo`.
    let que: DocumentoRevelado.GestoMascara?
    let anterior: Documento
    let base: DocumentoRevelado
    /// La elegida al empezar.
    let elegida: Int64?
    let desde: CGPoint
    /// Con qué se junta a la elegida lo que se dibuja (`add`, `subtract`, `intersect`); si no, es una máscara nueva.
    let op: String?
    var movido = false
    /// Con las flechas, y no con el ratón.
    var fino = false
    var trazo: [CGPoint] = []
    var borra = false
    /// Con el cuentagotas: la clase del rango, en cuál de los que hay (ninguno, uno nuevo) y si se añade a lo que lleva (⇧).
    var rango: (clase: String, parte: Int?, suma: Bool)?

    /// Cómo se llama en «Deshacer».
    @MainActor func nombre(clase: String?) -> String {
        if let op { return Modelo.operacionesDeMascara.first { $0.op == op }?.paso ?? "Añadir a la máscara" }
        if let rango, elegida != nil { return rango.clase == "colorRange" ? "Elegir el color" : "Elegir el tono" }
        if que == nil, elegida != nil { return borra ? "Borrar con el pincel" : "Pintar en la máscara" }
        guard case let .agarre(a) = que else { return "Añadir máscara" }
        return switch (clase, a.asa) {
        case (_, 0): "Mover la máscara"
        case ("radial", 5): "Girar la máscara"
        case ("radial", _): "Cambiar el tamaño de la máscara"
        default: "Estirar la máscara"
        }
    }
}

/// Las manos sobre las máscaras (T069, M3): dibujar un degradado de un arrastre, moverlo, estirarlo y girarlo sobre la foto, y verlo
/// en rojo. La geometría es la de Lightcraft, en el motor; aquí, qué se coge, y un paso de deshacer por gesto.
extension Modelo {
    /// Si las máscaras se cogen sobre la foto: con su sección abierta y ninguna otra herramienta del visor en marcha.
    var manosMascara: Bool {
        esRevelado && mostrarInspector && !soloSeVe && desplegadas.contains(Self.seccionMascaras) && !herramientaRecorte && !herramientaRetocar && !herramientaLineas
            && cuentagotas == nil && ajusteEnFoto == nil && !mostrandoAntes
    }

    /// La máscara que se ve en rojo: la elegida, si se pidió con O o si aún no tiene ajustes y sin el rojo no se vería dónde llega.
    /// Mientras se mueve un deslizador, no: se está mirando su efecto.
    var mascaraEnRojo: Int64? {
        guard manosMascara, let e = mascaraElegida, !arrastrandoControl, mascaras.first(where: { $0.id == e })?.visible == true else { return nil }
        return verMascara || sinAjustes(e) ? e : nil
    }

    /// Al abrir o cerrar algo que cambia si las máscaras se cogen sobre la foto.
    func manosAlDia() {
        if !manosMascara { elegirAsaMascara(nil) }
        ponerVistaMascaras()
        rojoAlDia()
    }

    /// Vuelve a pedir la vista si lo que tiene que verse en rojo ya no es lo que se ve.
    func rojoAlDia() {
        if editada != nil, loDeEncima != ultimoEncima { pedirRevelado() }
    }

    func ponerVistaMascaras() {
        // Mientras se pinta no hay asas que mover, y el documento pesa: cada paso trae sus trazos.
        if let g = gestoMascara, g.que == nil { return }
        if pintando, let i = info, let r = try? revelado?.radioPincel(ancho: i.width, alto: i.height), r != radioVistaPincel { radioVistaPincel = r }
        let v = info.flatMap { i in manosMascara && !mascaras.isEmpty ? try? revelado?.vistaMascaras(ancho: i.width, alto: i.height) : nil } ?? []
        if v != vistaMascaras { vistaMascaras = v }
    }

    /// Con el pincel en la mano.
    var pintando: Bool { dibujandoMascara == Self.clasePincel }
    /// Con el cuentagotas de un rango en la mano (M5).
    var pinchando: Bool { dibujandoMascara.map(Mascara.rangos.contains) == true }

    /// La parte de la elegida en la que cae lo que se pinche; ninguna, una nueva. Deshacer puede llevarse la que había.
    var parteRango: Int? {
        guard let k = parteDelCuentagotas, let l = mascara?.partes, l.indices.contains(k), l[k].clase == dibujandoMascara else { return nil }
        return k
    }

    /// Prepara la herramienta de dibujar una máscara: el siguiente arrastre sobre la foto la pone. Intro la pone en el centro y Esc
    /// la deja. Con `op`, lo que se dibuje es otra parte de la elegida. El pincel se queda en la mano hasta Intro, Esc o «Hecho»:
    /// pinta en una máscara nueva o, con `enLaElegida`, en la que está elegida. El cuentagotas de un rango también se queda: con
    /// `parte`, para el rango que ya está ahí.
    func dibujarMascara(_ clase: String?, op: String? = nil, enLaElegida: Bool = false, parte: Int? = nil) {
        operacionMascara = clase == nil ? nil : op
        parteDelCuentagotas = clase == nil ? nil : parte
        if clase == Self.clasePincel || clase.map(Mascara.rangos.contains) == true, op == nil, !enLaElegida, parte == nil {
            elegidaAntesDePintar = mascaraElegida
            elegirMascara(nil)
        } else if clase == nil {
            // No se pintó nada: vuelve la que estaba.
            if let e = elegidaAntesDePintar, mascaraElegida == nil { elegirMascara(e) }
            elegidaAntesDePintar = nil
            if let c = controlElegido, esDePincel(c) { elegirControl(nil) }
        }
        if clase != nil {
            herramientaRecorte = false
            herramientaRetocar = false
            herramientaLineas = false
            cuentagotas = nil
            ajusteEnFoto = nil
            if verAntes { verAntes = false }
            if comparar { comparar = false }
        }
        if clase != nil { elegirAsaMascara(nil) }
        dibujandoMascara = clase
        if let m = monitorDibujo {
            NSEvent.removeMonitor(m)
            monitorDibujo = nil
        }
        guard clase != nil else { return }
        ponerVistaMascaras()
        monitorDibujo = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
            let suya = MainActor.assumeIsolated { self?.teclaDibujo(e) ?? false }
            return suya ? nil : e
        }
    }

    private func teclaDibujo(_ e: NSEvent) -> Bool {
        guard let clase = dibujandoMascara, !hojaDelante, e.window?.attachedSheet == nil else { return false }
        if let campo = e.window?.firstResponder as? NSTextView, campo.isEditable { return false }
        // Los corchetes cambian el tamaño, como en Lightroom. En un teclado español van con ⌥: se mira la letra, no la tecla.
        if pintando, !e.modifierFlags.contains(.command), let n = ["[": -1.0, "]": 1][e.characters ?? ""],
           let c = Pincel.controles.first(where: { $0.id == Pincel.prefijo + "tamano" }) {
            previsualizar(c, enseñado: c.cuantizar(enseñado(c) * (n > 0 ? 1.1 : 1 / 1.1) + n * 0.5))
            return true
        }
        guard e.modifierFlags.isDisjoint(with: [.command, .option, .control]) else { return false }
        switch e.keyCode {
        case 53:
            if let g = gestoMascara {
                gestoMascara = nil
                acabarArrastre()
                previsualizar(g.anterior, elegida: g.elegida)
            }
            dibujarMascara(nil)
        case 36, 76:
            guard gestoMascara == nil else { return true }
            ponerEnElCentro(clase)
        default: return false
        }
        return true
    }

    /// Pone la que se iba a dibujar en el centro, o el rango de las altas luces; el pincel, y un cuentagotas que ya eligió o que es de
    /// un color, sólo se sueltan.
    func ponerEnElCentro(_ clase: String) {
        let (op, suelta) = (operacionMascara, clase == Self.clasePincel || clase == "colorRange" || parteRango != nil)
        dibujarMascara(nil)
        guard !suelta else { return }
        if let op { anadirParte(clase, op) } else { anadirMascara(clase) }
    }

    /// Lo que se coge en `p` (en el lienzo); `tolerancia`, 10 px de pantalla en sus unidades.
    func agarreMascara(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat) -> AgarreMascara? {
        guard manosMascara, let r = revelado, let i = info, tam.width > 0, tam.height > 0 else { return nil }
        return try? r.agarreMascara(en: CGPoint(x: p.x / tam.width, y: p.y / tam.height), lienzo: tam, tolerancia: tolerancia,
                                    elegida: mascaraElegida, ancho: i.width, alto: i.height)
    }

    func empezarGestoMascara(en p: CGPoint, lienzo tam: CGSize, tolerancia: CGFloat, alt: Bool = false, mayusculas: Bool = false) {
        guard manosMascara, let r = revelado, tam.width > 0, tam.height > 0 else { return }
        let que: DocumentoRevelado.GestoMascara
        if pintando {
            gestoMascara = GestoEnMascara(que: nil, anterior: documento, base: r, elegida: mascaraElegida, desde: CGPoint(x: p.x / tam.width, y: p.y / tam.height),
                                          op: operacionMascara)
            pintar(en: p, lienzo: tam, alt: alt, une: mayusculas)
            return
        } else if pinchando, let clase = dibujandoMascara {
            var g = GestoEnMascara(que: nil, anterior: documento, base: r, elegida: mascaraElegida, desde: CGPoint(x: p.x / tam.width, y: p.y / tam.height),
                                   op: operacionMascara)
            g.rango = (clase, parteRango, mayusculas)
            gestoMascara = g
            pinchar(en: p, lienzo: tam)
            return
        } else if let clase = dibujandoMascara, let c = Self.clasesDeMascara.first(where: { $0.clase == clase }) {
            que = .dibujar(clase: clase, nombre: Mascara.nombreLibre(c.corto, entre: mascaras), op: operacionMascara)
        } else if let a = agarreMascara(en: p, lienzo: tam, tolerancia: tolerancia) {
            que = .agarre(a)
        } else { return }
        let antes = mascaraElegida
        if case let .agarre(a) = que {
            elegirMascara(a.mascara)
            // La que se pulsa es la que afinan luego las flechas.
            elegirAsaMascara(a)
        }
        gestoMascara = GestoEnMascara(que: que, anterior: documento, base: r, elegida: antes, desde: CGPoint(x: p.x / tam.width, y: p.y / tam.height),
                                      op: operacionMascara)
    }

    /// El color o el tono de un punto, en su rango; al arrastrar, el del último.
    private func pinchar(en p: CGPoint, lienzo tam: CGSize) {
        guard var g = gestoMascara, let x = g.rango, let s = revelador?.sesion, let c = Self.clasesDeMascara.first(where: { $0.clase == x.clase }),
              tam.width > 0, tam.height > 0 else { return }
        let q = CGPoint(x: min(max(p.x / tam.width, 0), 1), y: min(max(p.y / tam.height, 0), 1))
        guard g.trazo.last != q else { return }
        g.trazo = [q]
        do {
            let (d, id) = try s.elegirRango(g.base, en: q, clase: x.clase, parte: x.parte, op: g.op,
                                            nombre: Mascara.nombreLibre(c.corto, entre: g.elegida == nil ? mascaras.filter { $0.id != mascaraElegida } : mascaras),
                                            suma: x.suma, elegida: g.elegida)
            g.movido = true
            gestoMascara = g
            previsualizar(.proceso2(d), elegida: id)
        } catch { aviso = "\(c.nombre): \(error)" }
    }

    /// Un punto más del trazo; el primero ya pinta, y con ⇧ sigue en recta desde el final del anterior.
    private func pintar(en p: CGPoint, lienzo tam: CGSize, alt: Bool, une: Bool) {
        guard var g = gestoMascara, let i = info, tam.width > 0, tam.height > 0 else { return }
        let q = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
        guard g.trazo.last != q else { return }
        g.trazo.append(q)
        g.movido = true
        g.borra = pincel.borra != alt
        gestoMascara = g
        do {
            let (d, id) = try g.base.pintandoMascara(g.trazo, con: pincel, borra: g.borra, une: une && g.trazo.count == 1,
                                                    nombre: Mascara.nombreLibre("Pincel", entre: g.elegida == nil ? mascaras.filter { $0.id != mascaraElegida } : mascaras),
                                                    op: g.op, elegida: g.elegida, ancho: i.width, alto: i.height)
            previsualizar(.proceso2(d), elegida: id)
        } catch { aviso = "Pincel: \(error)" }
    }

    func moverGestoMascara(a p: CGPoint, lienzo tam: CGSize, escala: CGFloat, alt: Bool, mayusculas: Bool) {
        guard var g = gestoMascara, let i = info, tam.width > 0, tam.height > 0 else { return }
        guard let que = g.que else { return g.rango == nil ? pintar(en: p, lienzo: tam, alt: alt, une: false) : pinchar(en: p, lienzo: tam) }
        let hasta = CGPoint(x: p.x / tam.width, y: p.y / tam.height)
        // Un clic con pulso no mueve ni dibuja nada: hacen falta 3 px de pantalla.
        guard g.movido || hypot((hasta.x - g.desde.x) * tam.width, (hasta.y - g.desde.y) * tam.height) >= 3 * escala else { return }
        g.movido = true
        gestoMascara = g
        do {
            let (d, id) = try g.base.arrastrandoMascara(que, desde: g.desde, hasta: hasta, alt: alt, mayusculas: mayusculas, fino: g.fino,
                                                       elegida: mascaraElegida, ancho: i.width, alto: i.height)
            guard .proceso2(d) != documento else { return }
            previsualizar(.proceso2(d), elegida: id)
        } catch { aviso = "Máscara: \(error)" }
    }

    /// El asa que mueven las flechas (`mask_keys` de Lightcraft): la que se acaba de pulsar, y desde ella las demás con Tab. Sin
    /// ninguna, ← y → siguen siendo la foto anterior y la siguiente.
    func elegirAsaMascara(_ a: AgarreMascara?) {
        guard a != asaMascara else { return }
        if pulsacion?.id == Self.idAsaMascara { acabarPulsacion() }
        asaMascara = a
        if a != nil {
            elegirControl(nil)
            elegirPuntoCurva(nil)
        }
        if let v = monitorAsaMascara, a == nil {
            NSEvent.removeMonitor(v)
            monitorAsaMascara = nil
        } else if monitorAsaMascara == nil, a != nil {
            monitorAsaMascara = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
                let suya = MainActor.assumeIsolated { self?.teclaAsaMascara(e) ?? false }
                return suya ? nil : e
            }
        }
    }

    /// Una tecla con un asa de máscara elegida; devuelve si era suya.
    func teclaAsaMascara(_ e: NSEvent) -> Bool {
        let flecha = (123...126).contains(e.keyCode)
        if e.type == .keyUp {
            guard pulsacion?.id == Self.idAsaMascara, flecha else { return false }
            acabarPulsacion()
            return true
        }
        guard let asa = asaMascara, espacio == .darkroom, !hojaDelante, let w = e.window, w.attachedSheet == nil, !w.isSheet else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        // Mantener una flecha es un paso; cualquier otra tecla lo cierra antes de hacer lo suyo.
        if pulsacion?.id == Self.idAsaMascara, !e.isARepeat { acabarPulsacion() }
        guard manosMascara, dibujandoMascara == nil, let v = vistaMascaras.first(where: { $0.id == asa.mascara }), v.sitio(asa) != nil else {
            // Deshacer, u otra cosa, se llevó la máscara o la parte.
            elegirAsaMascara(nil)
            return false
        }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .control]), flecha || !mods.contains(.option) else { return false }
        // Con el botón del ratón apretado manda el ratón.
        if gestoMascara != nil, pulsacion == nil { return flecha || e.keyCode == 48 }
        switch e.keyCode {
        case 48:
            let otra = v.asaSiguiente(de: asa, atras: mods.contains(.shift))
            // Con el acceso total por teclado de macOS, tras la última Tab sigue por la ventana; si no, da la vuelta.
            if otra == nil, NSApp.isFullKeyboardAccessEnabled {
                elegirAsaMascara(nil)
                return false
            }
            elegirAsaMascara(otra ?? v.asaSiguiente(de: AgarreMascara(mascara: v.id, parte: -1, asa: 0), atras: mods.contains(.shift)))
        case 53: elegirAsaMascara(nil)
        case 123...126:
            let n = mods.contains(.shift) ? 10.0 : 1.0
            moverAsaMascara(asa, dx: e.keyCode == 123 ? -n : e.keyCode == 124 ? n : 0, dy: e.keyCode == 126 ? -n : e.keyCode == 125 ? n : 0,
                            alt: mods.contains(.option))
        default: return false
        }
        return true
    }

    /// Una flecha: lo que arrastrar esa asa con el ratón, en una vista de 1 × 1. Mantenida, el arrastre crece desde donde empezó.
    private func moverAsaMascara(_ asa: AgarreMascara, dx: Double, dy: Double, alt: Bool) {
        guard let img = editada else { return }
        if gestoMascara == nil {
            guard let r = revelado, let p = vistaMascaras.first(where: { $0.id == asa.mascara })?.sitio(asa) else { return }
            var g = GestoEnMascara(que: .agarre(asa), anterior: documento, base: r, elegida: mascaraElegida, desde: p, op: nil)
            (g.movido, g.fino) = (true, true)
            gestoMascara = g
            pulsacion = Pulsacion(id: Self.idAsaMascara, antes: documento)
            sitioAsaMascara = p
        }
        guard let s = sitioAsaMascara else { return }
        let p = VistaMascara.paso(dx: dx, dy: dy, en: CGSize(width: img.width, height: img.height))
        let hasta = CGPoint(x: s.x + p.dx, y: s.y + p.dy)
        sitioAsaMascara = hasta
        moverGestoMascara(a: hasta, lienzo: CGSize(width: 1, height: 1), escala: 1, alt: alt, mayusculas: false)
        cerrarPulsacionSola()
    }

    func terminarGestoMascara() {
        guard let g = gestoMascara else { return }
        gestoMascara = nil
        guard g.movido else { return }
        if g.que == nil {
            // El pincel y el cuentagotas siguen en la mano, y lo siguiente va a la misma parte.
            if let x = g.rango, x.parte == nil { parteDelCuentagotas = (mascara?.partes.count ?? 1) - 1 }
            operacionMascara = nil
            elegidaAntesDePintar = nil
            ponerVistaMascaras()
        } else { dibujarMascara(nil) }
        var clase: String?
        if case let .agarre(a) = g.que { clase = mascaras.first { $0.id == a.mascara }?.partes.dropFirst(a.parte).first?.clase }
        confirmar(documento, desde: g.anterior, nombre: g.nombre(clase: clase))
    }
}

extension Darkroom {
    /// Las máscaras sobre la foto: lo que se dibuja y los gestos. Mientras se mueve un deslizador, nada tapa su efecto.
    var capaMascaras: LienzoVisor.CapaMascaras? {
        guard m.manosMascara, m.dibujandoMascara != nil || !m.mascaras.isEmpty else { return nil }
        let m = self.m
        return LienzoVisor.CapaMascaras(
            dibujo: .init(vistas: m.arrastrandoControl || m.pintando || m.pinchando ? [] : m.vistaMascaras, elegida: m.mascaraElegida, dibujando: m.dibujandoMascara != nil,
                          asa: m.asaMascara),
            pincel: m.pintando ? .init(radio: m.pincel.radio * m.radioVistaPincel, duro: m.pincel.duro, borra: m.pincel.borra) : nil,
            haciendo: { m.gestoMascara?.que },
            toca: { m.agarreMascara(en: $0, lienzo: $1, tolerancia: $2) },
            empezar: { m.empezarGestoMascara(en: $0, lienzo: $1, tolerancia: $2, alt: $3, mayusculas: $4) },
            mover: { m.moverGestoMascara(a: $0, lienzo: $1, escala: $2, alt: $3, mayusculas: $4) },
            terminar: { m.terminarGestoMascara() })
    }
}

extension LienzoVisor {
    struct CapaMascaras {
        struct Dibujo: Equatable {
            var vistas: [VistaMascara]
            var elegida: Int64?
            /// Con la herramienta de dibujar un degradado preparada: el cursor es la cruz.
            var dibujando: Bool
            /// La que mueven las flechas.
            var asa: AgarreMascara?
        }
        /// El círculo del pincel: el radio, en anchos de la vista, y hasta dónde pinta entero, en radios.
        struct Circulo: Equatable {
            var radio: Double
            var duro: Double
            var borra: Bool
        }
        var dibujo: Dibujo
        var pincel: Circulo?
        /// El gesto en marcha, si lo hay.
        var haciendo: () -> DocumentoRevelado.GestoMascara?
        /// Lo que hay en un punto: el punto, el tamaño del lienzo y la tolerancia (10 px de pantalla).
        var toca: (CGPoint, CGSize, CGFloat) -> AgarreMascara?
        /// Pulsar: el punto, el tamaño del lienzo, la tolerancia, y si va con ⌥ y con ⇧.
        var empezar: (CGPoint, CGSize, CGFloat, Bool, Bool) -> Void
        /// Arrastrar: el punto, el tamaño del lienzo, lo que mide en él un píxel de pantalla, y si va con ⌥ y con ⇧.
        var mover: (CGPoint, CGSize, CGFloat, Bool, Bool) -> Void
        var terminar: () -> Void
    }

    /// Las líneas y las asas de la elegida, y el centro de todas (`component_outline` y `pin` de Lightcraft), del mismo tamaño a
    /// cualquier aumento. Cada trazo blanco va sobre uno negro: sobre un cielo claro, el blanco solo no se ve.
    func dibujarMascaras(_ d: CapaMascaras.Dibujo, en ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1
        let en = { (p: CGPoint) in CGPoint(x: p.x * self.bounds.width, y: p.y * self.bounds.height) }
        func traza(_ alfa: CGFloat, _ ancho: CGFloat, _ camino: () -> Void) {
            for (color, w) in [(NSColor.black.withAlphaComponent(0.45 * alfa), ancho + 1.6), (NSColor.white.withAlphaComponent(alfa), ancho)] {
                ctx.setStrokeColor(color.cgColor)
                ctx.setLineWidth(w / a)
                camino()
                ctx.strokePath()
            }
        }
        func circulo(_ p: CGPoint, _ r: CGFloat) -> CGRect { CGRect(x: p.x - r / a, y: p.y - r / a, width: 2 * r / a, height: 2 * r / a) }
        for v in d.vistas where v.id == d.elegida {
            for parte in v.partes {
                for l in parte.lineas { traza(l.final ? 0.5 : 0.9, 1.2) { ctx.addLines(between: l.puntos.map(en)) } }
                if let giro = parte.asa(5).map(en), let lado = parte.asa(1).map(en) { traza(0.8, 1) { ctx.addLines(between: [lado, giro]) } }
                for asa in parte.asas where asa.asa != 0 {
                    guard let p = asa.en.map(en) else { continue }
                    traza(1, 1.5) { ctx.addEllipse(in: circulo(p, asa.asa == 5 ? 4 : 5)) }
                }
            }
        }
        // Los centros, encima de todo; el de la elegida, el último.
        for v in d.vistas.filter({ $0.id != d.elegida }) + d.vistas.filter({ $0.id == d.elegida }) {
            for parte in v.partes {
                guard let p = parte.asa(0).map(en) else { continue }
                ctx.setFillColor(v.id == d.elegida ? NSColor(srgbRed: 0x92 / 255, green: 0x55 / 255, blue: 0x2F / 255, alpha: 1).cgColor
                                 : NSColor(white: 0.78, alpha: 1).cgColor)
                ctx.fillEllipse(in: circulo(p, 6))
                traza(1, 1.5) { ctx.addEllipse(in: circulo(p, 6)) }
            }
        }
        if let g = d.asa, let p = d.vistas.first(where: { $0.id == g.mascara })?.sitio(g).map(en) { dibujarAro(en: p, ctx) }
    }

    /// Lo que mueven las flechas: del color de la marca sobre negro.
    func resaltar(_ ctx: CGContext, _ camino: () -> Void) {
        for (color, ancho) in [(NSColor.black.withAlphaComponent(140 / 255), 5.0), (NSColor(Tema.cedro), 2.5)] {
            ctx.setStrokeColor(color.cgColor)
            ctx.setLineWidth(ancho / (enclosingScrollView?.magnification ?? 1))
            camino()
            ctx.strokePath()
        }
    }

    func dibujarAro(en p: CGPoint, _ ctx: CGContext) {
        let r = 11 / (enclosingScrollView?.magnification ?? 1)
        resaltar(ctx) { ctx.addEllipse(in: CGRect(x: p.x - r, y: p.y - r, width: 2 * r, height: 2 * r)) }
    }

    /// El círculo del pincel donde está el puntero o, con el puntero fuera de la foto, en medio de lo que se ve: así se ve
    /// cambiar el tamaño desde el inspector. El de dentro, hasta donde pinta entero. A trazos si quita.
    func dibujarPincel(_ c: CapaMascaras.Circulo, en ctx: CGContext) {
        let a = enclosingScrollView?.magnification ?? 1
        let p = punteroPincel ?? CGPoint(x: visibleRect.midX, y: visibleRect.midY)
        let r = max(c.radio * bounds.width, 1 / a)
        for (radio, alfa) in [(r, 1.0), (r * max(c.duro, 0.05), 0.5)] {
            for (color, ancho) in [(NSColor.black.withAlphaComponent(0.45 * alfa), 2.6), (NSColor.white.withAlphaComponent(alfa), 1.0)] {
                ctx.setStrokeColor(color.cgColor)
                ctx.setLineWidth(ancho / a)
                ctx.setLineDash(phase: 0, lengths: c.borra ? [6 / a, 4 / a] : [])
                ctx.strokeEllipse(in: CGRect(x: p.x - radio, y: p.y - radio, width: 2 * radio, height: 2 * radio))
            }
        }
        ctx.setLineDash(phase: 0, lengths: [])
    }

    /// El cursor sobre las máscaras: la cruz al dibujar, la mano al mover, y en un asa, hacia dónde va.
    func cursorDeMascara(_ e: NSEvent) -> NSCursor? {
        guard let c = mascaras else { return nil }
        if c.dibujo.dibujando { return .crosshair }
        let haciendo = c.haciendo(), p = convert(e.locationInWindow, from: nil)
        var cogido: AgarreMascara?
        if case let .agarre(a) = haciendo { cogido = a } else if haciendo == nil { cogido = c.toca(p, bounds.size, 10 / (enclosingScrollView?.magnification ?? 1)) }
        guard let g = cogido else { return .arrow }
        guard g.asa != 0, let v = c.dibujo.vistas.first(where: { $0.id == g.mascara }), v.partes.indices.contains(g.parte),
              let centro = v.partes[g.parte].asa(0), let asa = v.partes[g.parte].asa(g.asa)
        else { return haciendo == nil ? .openHand : .closedHand }
        let (dx, dy) = ((asa.x - centro.x) * bounds.width, (asa.y - centro.y) * bounds.height)
        if g.asa == 5 { return Self.cursor(.girar(Double(atan2(dy, dx)) + .pi / 2)) }
        let cuarto = (Int((atan2(dy, dx) / (.pi / 4)).rounded()) + 8) % 4
        return Self.cursor(.estirar([.horizontal, .noroesteSureste, .vertical, .noresteSuroeste][cuarto]))
    }
}
