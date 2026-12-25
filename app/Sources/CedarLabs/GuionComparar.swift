import AppKit
import CedarKit
import ImageIO

/// Comparar dos fotos (T087) por la app: la que se fija, los dos visores a la vez, las flechas y las teclas, y lo que pasa cuando la
/// fija cambia o deja de estar.
extension Guion {
    /// Una foto con detalle, distinta por `tono`.
    private func fotoDePrueba(_ w: Int, _ h: Int, tono: UInt32, en url: URL) throws {
        var px = [UInt8](repeating: 255, count: w * h * 4)
        for y in 0..<h {
            for x in 0..<w {
                let i = (y * w + x) * 4, r = (UInt32(truncatingIfNeeded: x / 8 &* 73_856_093 ^ y / 8 &* 19_349_663) &* 2_654_435_761) >> 26
                px[i] = UInt8(30 + UInt32(150 * x / w) + r / 2 + tono % 40)
                px[i + 1] = UInt8(30 + UInt32(150 * y / h) + r / 2)
                px[i + 2] = UInt8(60 + r + tono % 90)
            }
        }
        guard let esp = CGColorSpace(name: CGColorSpace.sRGB), let p = CGDataProvider(data: Data(px) as CFData),
              let img = CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: w * 4, space: esp,
                                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue), provider: p, decode: nil, shouldInterpolate: false, intent: .defaultIntent),
              let d = CGImageDestinationCreateWithURL(url as CFURL, "public.jpeg" as CFString, 1, nil) else { throw CedarError(codigo: 99, mensaje: "sin imagen") }
        CGImageDestinationAddImage(d, img, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
        guard CGImageDestinationFinalize(d) else { throw CedarError(codigo: 99, mensaje: "no se escribió") }
    }

    /// Lo que más se aparta un canal entre dos imágenes del mismo tamaño; `nil` si no se pueden comparar.
    private func distancia(_ a: CGImage?, _ b: CGImage?) -> Int? {
        guard let a, let b, a.width == b.width, a.height == b.height, let da = bytes(a), let db = bytes(b), da.count == db.count else { return nil }
        return da.withUnsafeBytes { (x: UnsafeRawBufferPointer) in
            db.withUnsafeBytes { (y: UnsafeRawBufferPointer) in
                var peor = 0
                for i in 0..<x.count { peor = max(peor, abs(Int(x[i]) - Int(y[i]))) }
                return peor
            }
        }
    }

    private func memoria() -> Double {
        var i = task_vm_info_data_t(), n = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let r = withUnsafeMutablePointer(to: &i) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(n)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &n) } }
        return r == KERN_SUCCESS ? Double(i.phys_footprint) / 1e6 : .nan
    }

    func compararT087(_ m: Modelo) async {
        guard let b = m.biblioteca, let w = ventanaApp else { return exige(false, "comparar: sin biblioteca o sin ventana") }
        let fm = FileManager.default, carpeta = fm.temporaryDirectory.appendingPathComponent("cedar_comparar_\(UUID().uuidString)")
        defer { try? fm.removeItem(at: carpeta) }
        var urls: [URL] = []
        do {
            try fm.createDirectory(at: carpeta, withIntermediateDirectories: true)
            for (n, (an, al)) in [(4000, 3000), (3000, 4000), (4000, 3000), (4500, 3000)].enumerated() {
                urls.append(carpeta.appendingPathComponent("par_\(n + 1).jpg"))
                try fotoDePrueba(an, al, tono: UInt32(n * 23 + 7), en: urls[n])
            }
        } catch { return exige(false, "comparar: \(error)") }
        await m.importar(urls)
        let ids = urls.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent }?.id }
        guard ids.count == 4 else { return exige(false, "comparar: entraron \(ids.count) de 4") }
        // En la biblioteca de prueba hay más: sólo se miran éstas.
        func abierta(_ id: Int64, _ que: String, tope: Double = 6) async -> Double? {
            let t = await esperar(tope: tope) { m.seleccion == id && m.editada != nil && m.documentoVisto == m.documento }
            exige(t != nil, "comparar, \(que): se ve la \(m.seleccion.flatMap { ids.firstIndex(of: $0) }.map { "\($0 + 1)" } ?? "otra") y no la \(ids.firstIndex(of: id)! + 1)")
            return t
        }
        func visores() -> (fijo: ScrollVisor, activo: ScrollVisor)? {
            guard let f = m.acople.fijo, let a = m.acople.activo, f.window != nil, a.window != nil, f !== a else { return nil }
            return (f, a)
        }
        /// Cuánto se aparta el centro de lo que se ve en una del mismo sitio en la otra, en puntos de pantalla.
        func desvio() -> Double {
            guard let v = visores() else { return .infinity }
            func centro(_ s: ScrollVisor) -> (CGPoint, CGSize) {
                let d = s.documentView!.frame.size, r = s.contentView.bounds
                return (CGPoint(x: r.midX / d.width, y: r.midY / d.height), CGSize(width: d.width * s.magnification, height: d.height * s.magnification))
            }
            let (a, ta) = centro(v.fijo), (c, tc) = centro(v.activo)
            return max(abs(a.x - c.x) * max(ta.width, tc.width), abs(a.y - c.y) * max(ta.height, tc.height))
        }
        func ordenadas() -> [Int] { m.ordenStudio.compactMap { ids.firstIndex(of: $0.id) } }
        m.elegidas = Set(ids)
        m.espacio = .darkroom
        await m.seleccionar(ids[0])
        _ = await abierta(ids[0], "la primera")
        await finDeEvento("la primera abierta")
        try? await Task.sleep(for: .milliseconds(600))
        exige(ordenadas() == [0, 1, 2, 3], "comparar: el orden \(ordenadas())")
        w.makeFirstResponder(nil)

        // (V5) Lo que tarda mover un control sin comparar, para después.
        func tarda() async -> Double {
            guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) else { return .nan }
            var t: [Double] = []
            // Lo que se abrió justo antes sigue revelándose entero un momento: se mide sin eso, con una y con dos.
            try? await Task.sleep(for: .milliseconds(1200))
            for k in 0..<21 {
                let antes = m.documento, v = k % 2 == 0 ? 0.4 : 0.2
                let t0 = DispatchTime.now().uptimeNanoseconds
                m.previsualizar(c, enseñado: v)
                m.confirmar(c, desde: antes)
                while m.documentoVisto != m.documento, DispatchTime.now().uptimeNanoseconds - t0 < 3_000_000_000 { try? await Task.sleep(for: .milliseconds(1)) }
                t.append(Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6)
                try? await Task.sleep(for: .milliseconds(60))
            }
            return t.sorted()[10]
        }
        let sola = await tarda(), antes = memoria()
        weak var deLaFija = m.sesionMotor
        let documentoA = m.documento

        // C: la que se ve se queda, y a su derecha se abre otra.
        let t0 = DispatchTime.now().uptimeNanoseconds
        tecla("c", 8, w)
        await finDeEvento("C")
        exige(m.fija?.id == ids[0] && m.fija?.vista != nil, "comparar, C: la fija es \(m.fija.map { "\($0.id)" } ?? "ninguna")\(m.fija?.vista == nil ? ", sin imagen" : "")")
        _ = await abierta(ids[1], "C")
        let entrar = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6
        exige(entrar <= 1000, "comparar: la otra tarda \(Int(entrar)) ms en verse")
        await finDeEvento("las dos")
        exige(await esperar(tope: 6) { m.fija?.entera != nil } != nil, "comparar: la fija no llega entera")
        try? await Task.sleep(for: .milliseconds(400))
        await capturar("86_comparar")
        let despues = memoria()
        exige(deLaFija == nil, "comparar: la sesión de la fija sigue abierta")
        exige(m.documento != documentoA, "comparar: a la derecha siguen los ajustes de la fija")

        // (V1) La fija, contra revelar su documento aparte.
        func laFijaEsLaSuya(_ que: String) async {
            guard let f = m.fija, let foto = m.fotoFija, let s = try? await Revelador.abrir(foto.path), let doc = try? m.documentoDe(f.id) else {
                return exige(false, "comparar, \(que): no se puede revelar la fija aparte")
            }
            s.usarGPU(Modelo.gpu)
            let r = Revelador(sesion: s), lado = max(s.info.width, s.info.height)
            for (cual, img, l) in [("a la vista", f.vista, min(Modelo.ladoVista, lado)), ("entera", f.entera, lado)] {
                let otra = try? await r.revelar(doc, ladoMayor: l)?.imagen
                let d = distancia(img, otra)
                exige(d.map { $0 <= 1 } ?? false, "comparar, \(que): la fija \(cual) se aparta \(d.map { "\($0) niveles" } ?? "en el tamaño (\(img?.width ?? 0) × \(img?.height ?? 0) y \(otra?.width ?? 0) × \(otra?.height ?? 0))")")
            }
        }
        await laFijaEsLaSuya("al fijarla")

        // (V2) Los dos visores miran al mismo sitio.
        func entera(_ que: String) {
            guard let v = visores() else { return exige(false, "comparar, \(que): no hay dos visores") }
            for (n, s) in [("fija", v.fijo), ("activa", v.activo)] {
                exige(abs(s.magnification / (s.aumentoAjustado ?? 0) - 1) < 0.01, "comparar, \(que): la \(n) no se ve entera (\(s.magnification) de \(s.aumentoAjustado ?? 0))")
            }
        }
        entera("al entrar")
        exige(elegirEnMenus(["Visualización", "Tamaño real (100 %)"]) || elegirEnMenus(["View", "Tamaño real (100 %)"]), "comparar: no está el 100 % en el menú")
        await finDeEvento("100 %")
        try? await Task.sleep(for: .milliseconds(200))
        var peor = 0.0
        if let v = visores() {
            exige(v.fijo.magnification == 1 && v.activo.magnification == 1, "comparar, 100 %: \(v.fijo.magnification) y \(v.activo.magnification)")
            exige(desvio() <= 1, "comparar, 100 %: se apartan \(desvio()) puntos")
            for (s, x, y, a) in [(v.activo, 0.3, 0.35, 1.0), (v.fijo, 0.62, 0.4, 1.0), (v.activo, 0.5, 0.6, 2.2), (v.fijo, 0.4, 0.55, 0.8)] {
                let d = s.documentView!.frame.size
                s.setMagnification(a, centeredAt: NSPoint(x: d.width * x, y: d.height * y))
                let r = s.contentView.bounds
                s.contentView.scroll(to: NSPoint(x: d.width * x - r.width / 2, y: d.height * y - r.height / 2))
                s.reflectScrolledClipView(s.contentView)
                await finDeEvento("mover un visor")
                peor = max(peor, desvio())
                exige(desvio() <= 1 && abs(v.fijo.magnification - v.activo.magnification) < 1e-6,
                      "comparar: al mover la \(s === v.fijo ? "fija" : "activa") se apartan \(desvio()) puntos, con \(v.fijo.magnification) y \(v.activo.magnification)")
            }
        } else { exige(false, "comparar: no hay dos visores al 100 %") }
        await capturar("87_comparar_de_cerca")
        await unaEncimaDeOtraT095(m, w, desvio: desvio, entera: entera)
        let mirando = m.acople.encuadre

        // (V3) Las flechas saltan la fija y se quedan en los extremos; al pasar, se mira al mismo sitio.
        let izq = String(UnicodeScalar(NSLeftArrowFunctionKey)!), der = String(UnicodeScalar(NSRightArrowFunctionKey)!), arriba = String(UnicodeScalar(NSUpArrowFunctionKey)!)
        tecla(der, 124, w, [.numericPad, .function])
        _ = await abierta(ids[2], "→")
        await finDeEvento("→")
        try? await Task.sleep(for: .milliseconds(300))
        func parte(_ e: EncuadreVisor?) -> [CGFloat] { [e?.centro.x ?? 9, e?.centro.y ?? 9, e?.aumento ?? 9] }
        let sigue = zip(parte(mirando), parte(m.acople.encuadre)).allSatisfy { abs($0 - $1) < 1e-6 }
        exige(sigue && desvio() <= 1, "comparar, →: se miraba a \(String(describing: mirando)) y ahora a \(String(describing: m.acople.encuadre)); se apartan \(desvio())")
        tecla(izq, 123, w, [.numericPad, .function])
        _ = await abierta(ids[1], "←")
        exige(m.fija?.id == ids[0], "comparar, ←: la fija es otra")
        // Otra vez ←: salta la fija y pasa a la de antes de ella, si la hay; con →, de vuelta.
        let previa = m.ordenStudio.firstIndex { $0.id == ids[0] }.flatMap { $0 > 0 ? m.ordenStudio[$0 - 1].id : nil }
        tecla(izq, 123, w, [.numericPad, .function])
        exige(await esperar(tope: 6) { m.seleccion == previa ?? ids[1] && m.editada != nil } != nil && m.fija?.id == ids[0], "comparar, ← con la fija al lado: no la salta")
        if previa != nil { tecla(der, 124, w, [.numericPad, .function]) }
        _ = await abierta(ids[1], "→ con la fija al lado")
        exige(m.fija?.id == ids[0], "comparar, → con la fija al lado: la fija es otra")
        // Lo de la derecha, sólo de ella.
        tecla("3", 20, w)
        await finDeEvento("3")
        exige(m.fotos.first { $0.id == ids[1] }?.rating == 3 && m.fotos.first { $0.id == ids[0] }?.rating == 0, "comparar: el 3 no ha marcado sólo la de la derecha")
        if let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "light.exposure" }) {
            let d = m.documento
            m.previsualizar(c, enseñado: 0.7)
            m.confirmar(c, desde: d)
            await finDeEvento("exposición a la derecha")
            exige((try? m.documentoDe(ids[0])) == documentoA && m.documento != d, "comparar: el ajuste ha cambiado la fija, o no la de la derecha")
            undo?.undo()
            await finDeEvento("deshecho")
            exige(m.documento == d, "comparar: deshacer no la deja como estaba")
        }
        let conDos = await tarda()

        // Cambian los ajustes de la fija sin abrirla.
        if let f = m.fotos.first(where: { $0.id == ids[0] }), case let .proceso2(d) = documentoA, let otro = try? d.fijando("light.exposure", -1.2) {
            do { try b.guardarAparte(otro, en: f) } catch { exige(false, "comparar: \(error)") }
            m.cargarMiniatura(f)
            exige(await esperar(tope: 6) { m.fija?.documento != documentoA && m.fija?.entera != nil } != nil, "comparar: la fija no se pone al día")
            try? await Task.sleep(for: .milliseconds(900))
            await laFijaEsLaSuya("tras cambiar sus ajustes")
            // (V1) También con recorte, que cambia lo que mide, y como negativo.
            let casos: [(String, () throws -> DocumentoRevelado)] = [
                ("con recorte", { try d.recortando("crop.set", #"{"rect": [0.1, 0.2, 0.7, 0.9]}"#, ancho: f.width, alto: f.height) }),
                ("como negativo", { try SesionMotor(ruta: f.path).medirNegativo(d.conMaterial("negative_bw")) }),
            ]
            for (que, hacer) in casos {
                do {
                    let caso = try hacer()
                    exige(caso != d, "comparar, \(que): el revelado no cambia")
                    try b.guardarAparte(caso, en: f)
                    m.fijaAlDia()
                    let llega = await esperar(tope: 8) { m.fija?.documento == .proceso2(caso) && m.fija?.entera != nil }
                    try? await Task.sleep(for: .milliseconds(900))
                    exige(llega != nil, "comparar, \(que): la fija no se pone al día")
                    await laFijaEsLaSuya(que)
                    if let x = m.fija, let e = x.entera { exige(x.pixeles == CGSize(width: e.width, height: e.height), "comparar, \(que): el visor cree que mide \(x.pixeles) y mide \(e.width) × \(e.height)") }
                } catch { exige(false, "comparar, \(que): \(error)") }
            }
        }

        // Cambiar de lado, y ↑.
        m.cambiarDeLado()
        _ = await abierta(ids[0], "cambiar de lado")
        exige(m.fija?.id == ids[1], "comparar, cambiar de lado: la fija no es la que estaba a la derecha")
        exige(await esperar(tope: 6) { m.fija?.entera != nil } != nil, "comparar, cambiar de lado: la fija no llega entera")
        await laFijaEsLaSuya("al cambiar de lado")
        w.makeFirstResponder(nil)
        tecla(arriba, 126, w, [.numericPad, .function])
        exige(await esperar(tope: 6) { m.fija?.id == ids[0] && m.seleccion != ids[0] && m.editada != nil } != nil, "comparar, ↑: la fija es la \(ids.firstIndex(of: m.fija?.id ?? 0).map { $0 + 1 } ?? 0)")
        await finDeEvento("↑")

        // (V4) Sin su original se dice en su sitio, y al quitarla se acaba.
        if let foto = m.fotoFija, let d = try? m.documentoDe(foto.id), case let .proceso2(r) = d, let otro = try? r.fijando("light.exposure", 0.9) {
            let aparte = carpeta.appendingPathComponent("aparte.jpg")
            try? fm.moveItem(atPath: foto.path, toPath: aparte.path)
            do { try b.guardarAparte(otro, en: foto) } catch { exige(false, "comparar: \(error)") }
            m.fijaAlDia()
            exige(await esperar(tope: 6) { m.fija?.fallo != nil } != nil && m.fija?.vista == nil && m.fija?.fallo?.contains("no está donde estaba") == true, "comparar: sin el original, la fija no lo dice")
            await finDeEvento("sin original")
            await capturar("88_comparar_sin_original")
            try? fm.moveItem(atPath: aparte.path, toPath: foto.path)
            m.quitar([foto.id])
            await finDeEvento("quitada")
            exige(m.fija == nil && !m.acople.enlazado && m.seleccion != foto.id && m.seleccion != nil, "comparar: quitar la fija no acaba la comparación")
            undo?.undo()
            await finDeEvento("devuelta")
        }

        // Otra vez, y Esc: queda la de la derecha, entera.
        await m.seleccionar(ids[2])
        _ = await abierta(ids[2], "antes de Esc")
        w.makeFirstResponder(nil)
        tecla("c", 8, w)
        exige(await esperar(tope: 6) { m.fija?.id == ids[2] && m.seleccion != ids[2] && m.editada != nil } != nil, "comparar: la segunda C no fija")
        await finDeEvento("C otra vez")
        tecla("\u{1B}", 53, w)
        await finDeEvento("Esc")
        try? await Task.sleep(for: .milliseconds(400))
        exige(m.fija == nil && m.acople.fijo == nil, "comparar, Esc: queda la fija, o su visor")
        // Entera, venga antes la orden o el sitio; y al cambiar la ventana, también, sin tocar un aumento elegido.
        if let s = m.acople.activo {
            func entera(_ que: String) { exige(abs(s.magnification / (s.aumentoAjustado ?? 0) - 1) < 0.01, "comparar, \(que): no se ve entera (\(s.magnification) de \(s.aumentoAjustado ?? 0))") }
            let marco = w.frame, menor = NSRect(x: marco.minX, y: marco.minY, width: marco.width * 0.8, height: marco.height * 0.7)
            for (que, f) in [("ventana menor", menor), ("ventana como estaba", marco)] {
                let de = s.magnification
                w.setFrame(f, display: true)
                exige(await esperar(tope: 2) { s.magnification != de && abs(m.aumento - s.magnification) < 1e-6 } != nil, "comparar, \(que): el modelo cree que el aumento es \(m.aumento) y es \(s.magnification)")
                entera(que)
            }
            m.zoom(.cien)
            exige(await esperar(tope: 2) { s.magnification == 1 && m.aumento == 1 } != nil, "comparar: el 100 % no llega")
            w.setFrame(menor, display: true)
            try? await Task.sleep(for: .milliseconds(300))
            exige(s.magnification == 1, "comparar: al cambiar la ventana, el 100 % pasa a \(s.magnification)")
            w.setFrame(marco, display: true)
            m.zoom(.ajustar)
            _ = await esperar(tope: 2) { s.magnification < 1 }
            entera("ajustada")
            for k in 1...4 {
                tecla("c", 8, w)
                _ = await esperar(tope: 6) { m.fija != nil && m.editada != nil && m.acople.fijo != nil }
                await finDeEvento("C \(k)")
                tecla("\u{1B}", 53, w)
                await finDeEvento("Esc \(k)")
                try? await Task.sleep(for: .milliseconds(200))
                entera("C y Esc, vez \(k)")
            }
        }
        if let s = m.acople.activo { exige(abs(s.magnification / (s.aumentoAjustado ?? 0) - 1) < 0.01, "comparar, Esc: la que queda no se ve entera (\(s.magnification) de \(s.aumentoAjustado ?? 0))") }
        exige(conDos <= sola * 1.1 + 3, "comparar: mover un control tarda \(conDos) ms, y sin comparar \(sola)")
        exige(despues - antes <= 400, "comparar: la fija añade \(Int(despues - antes)) MB")
        exige(m.aviso == nil, "comparar: queda un aviso delante: \(m.aviso ?? "")")
        paso("comparar_t087", ["entrar_ms": Int(entrar), "mover_sola_ms": sola, "mover_comparando_ms": conDos, "memoria_mb": Int(despues - antes), "peor_desvio_pt": peor])
        await capturar("89_comparar_soltada")
        await verElegidasT087(m, w, urls: urls, ids: ids, en: carpeta)
        m.espacio = .studio
        m.quitar(m.fotos.filter { $0.path.hasPrefix(carpeta.path) || $0.path.hasPrefix("/private" + carpeta.path) }.map(\.id))
        await finDeEvento("limpio")
    }
    /// Una encima de otra (T095), de ida y vuelta: los mismos visores, uno sobre otro y mirando al mismo sitio, de cerca y enteras.
    private func unaEncimaDeOtraT095(_ m: Modelo, _ w: NSWindow, desvio: () -> Double, entera: (String) -> Void) async {
        guard let f = m.acople.fijo, let a = m.acople.activo else { return exige(false, "encima: no hay dos visores") }
        func marco(_ v: NSView) -> CGRect { v.convert(v.bounds, to: nil) }
        let deLado = (marco(f), marco(a)), mirando = m.acople.encuadre, habia = m.fijaEncima
        exige(!habia && deLado.0.maxX <= deLado.1.minX && abs(deLado.0.midY - deLado.1.midY) < 1, "encima: no se empieza lado a lado")
        func cambia(_ titulo: String, encima: Bool) async {
            exige(elegirEnMenus(["Visualización", titulo]) || elegirEnMenus(["View", titulo]), "encima: no está «\(titulo)» en el menú")
            let llega = await esperar(tope: 3) { m.fijaEncima == encima && (encima ? marco(f).minY >= marco(a).maxY : marco(f).maxX <= marco(a).minX) }
            exige(llega != nil, "encima, «\(titulo)»: la fija está en \(marco(f)) y la otra en \(marco(a))")
            try? await Task.sleep(for: .milliseconds(200))
            exige(m.acople.fijo === f && m.acople.activo === a && f.window != nil && a.window != nil, "encima, «\(titulo)»: se han vuelto a montar los visores")
            exige(desvio() <= 1 && abs(f.magnification - a.magnification) < 1e-6, "encima, «\(titulo)»: se apartan \(desvio()) puntos, con \(f.magnification) y \(a.magnification)")
            let (x, y) = (mirando, m.acople.encuadre)
            exige(abs((x?.centro.x ?? 9) - (y?.centro.x ?? 0)) < 1e-6 && abs((x?.centro.y ?? 9) - (y?.centro.y ?? 0)) < 1e-6 && x?.aumento == y?.aumento,
                  "encima, «\(titulo)»: se miraba a \(String(describing: x)) y ahora a \(String(describing: y))")
        }
        await cambia("Las dos, una encima de otra", encima: true)
        exige(abs(marco(f).width - marco(a).width) < 1 && abs(marco(f).height - marco(a).height) <= 1 && marco(f).width > deLado.0.width * 1.9,
              "encima: miden \(marco(f).size) y \(marco(a).size)")
        await capturar("87b_comparar_encima")
        m.zoom(.ajustar)
        _ = await esperar(tope: 2) { abs(a.magnification / (a.aumentoAjustado ?? 0) - 1) < 0.01 }
        entera("una encima de otra")
        await capturar("87c_comparar_encima_enteras")
        m.fijaEncima = false
        _ = await esperar(tope: 3) { marco(f).maxX <= marco(a).minX }
        try? await Task.sleep(for: .milliseconds(200))
        entera("otra vez lado a lado")
        // De vuelta a como se miraba, y otra ida y vuelta de cerca.
        m.zoom(.cien)
        _ = await esperar(tope: 2) { a.magnification == 1 }
        // Los dos visores aplican el 100 % en dos turnos seguidos de la cola principal: moverlo entre uno y otro lo deshace el segundo (6 de 70
        // vueltas, 25-dic). Con uno ya a 1, el turno del otro está pedido, y éste va detrás.
        await turnoDeLaCola()
        if let e = mirando {
            let d = a.documentView!.frame.size, r = a.contentView.frame.size
            let z = e.aumento ?? 1
            a.setMagnification(z, centeredAt: NSPoint(x: d.width * e.centro.x, y: d.height * e.centro.y))
            a.contentView.scroll(to: NSPoint(x: d.width * e.centro.x - r.width / z / 2, y: d.height * e.centro.y - r.height / z / 2))
            a.reflectScrolledClipView(a.contentView)
            await finDeEvento("como se miraba")
        }
        exige(abs(marco(f).width - deLado.0.width) < 1 && abs(marco(a).minX - deLado.1.minX) < 1, "encima: al volver no miden lo de antes")
        m.fijaEncima = habia
    }

    /// (V6) Doce a la vez, en Studio.
    private func verElegidasT087(_ m: Modelo, _ w: NSWindow, urls: [URL], ids: [Int64], en carpeta: URL) async {
        var otras: [URL] = []
        do {
            for n in 5...12 {
                // Con otra cola es otro fichero para la biblioteca.
                let u = carpeta.appendingPathComponent("par_\(n).jpg")
                var d = try Data(contentsOf: urls[n % 4])
                d.append(Data("T087 \(n)".utf8))
                try d.write(to: u)
                otras.append(u)
            }
        } catch { return exige(false, "elegidas: \(error)") }
        await m.importar(otras)
        let todas = ids + otras.compactMap { u in m.fotos.first { $0.nombre == u.lastPathComponent }?.id }
        guard todas.count == 12 else { return exige(false, "elegidas: hay \(todas.count) de 12") }
        // Una, recortada y con otra luz: su tesela es la suya, no la de otra.
        if let b = m.biblioteca, let f = m.fotos.first(where: { $0.id == todas[5] }), case let .proceso2(d)? = try? m.documentoDe(f.id), let otro = try? d.fijando("light.exposure", 1.1) {
            do { try b.guardarAparte(otro, en: f) } catch { exige(false, "elegidas: \(error)") }
            m.cargarMiniatura(f)
        }
        m.espacio = .studio
        await m.seleccionar(todas[0])
        await miniaturasAlDia("elegidas", m, solo: Set(todas))
        m.elegidas = Set(todas)
        try? await Task.sleep(for: .milliseconds(500))
        let antes = memoria()
        w.makeFirstResponder(nil)
        let t0 = DispatchTime.now().uptimeNanoseconds
        tecla("n", 45, w)
        let llego = await esperar(tope: 12) { m.viendoElegidas && todas.allSatisfy { m.teselas[$0]?.imagen != nil } }
        let ms = Int(Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6)
        exige(llego != nil && ms <= 4000, "elegidas: las doce tardan \(ms) ms (llegaron \(m.teselas.count { $0.value.imagen != nil }))")
        await finDeEvento("doce a la vez")
        try? await Task.sleep(for: .milliseconds(500))
        let mas = memoria() - antes
        await capturar("90_ver_elegidas")
        for id in todas {
            guard let f = m.fotos.first(where: { $0.id == id }), let t = m.teselas[id], let img = t.imagen, let d = try? m.documentoDe(id),
                  let suya = try? SesionMotor(ruta: f.path).revelar(d, ladoMayor: t.lado) else { exige(false, "elegidas: la \(id) no se puede comparar"); continue }
            let dist = distancia(img, suya)
            exige(dist.map { $0 <= 1 } ?? false, "elegidas: la de «\(f.nombre)» se aparta \(dist.map { "\($0)" } ?? "en el tamaño")")
            exige(max(img.width, img.height) >= (m.ladosTeselas[id] ?? .max), "elegidas: «\(f.nombre)» se ve ampliada")
        }
        // → cambia la activa sin soltar las elegidas, y la tecla la marca sólo a ella.
        tecla(String(UnicodeScalar(NSRightArrowFunctionKey)!), 124, w, [.numericPad, .function])
        exige(await esperar(tope: 5) { m.seleccion == todas[1] && m.editada != nil } != nil && m.elegidas == Set(todas), "elegidas, →: la activa es otra, o se han soltado")
        tecla("4", 21, w)
        await finDeEvento("4")
        exige(m.fotos.filter { $0.rating == 4 }.map(\.id) == [todas[1]], "elegidas: el 4 marca \(m.fotos.count { $0.rating == 4 })")
        // La última no pasa a la primera foto de fuera.
        func activar(_ id: Int64) async {
            m.abrirDespues(id)
            exige(await esperar(tope: 5) { m.seleccion == id && m.editada != nil } != nil, "elegidas: no se abre la \(todas.firstIndex(of: id).map { $0 + 1 } ?? 0)")
        }
        let der = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        await activar(todas[11])
        tecla(der, 124, w, [.numericPad, .function])
        try? await Task.sleep(for: .milliseconds(300))
        exige(m.seleccion == todas[11] && m.elegidasALaVista.count == 12, "elegidas: la flecha se sale de las que se ven")
        // Con tres sueltas, salta las de en medio, que no se ven.
        await activar(todas[0])
        m.elegidas = [todas[0], todas[4], todas[9]]
        await finDeEvento("tres sueltas")
        tecla(der, 124, w, [.numericPad, .function])
        exige(await esperar(tope: 5) { m.seleccion == todas[4] && m.editada != nil } != nil && m.elegidasALaVista.count == 3,
              "elegidas, →: con tres sueltas pasa a la \(todas.firstIndex(of: m.seleccion ?? 0).map { $0 + 1 } ?? 0)")
        m.elegidas = Set(todas)
        await activar(todas[11])
        // En Darkroom no se ven, y no ocupan; al volver, siguen ahí.
        m.espacio = .darkroom
        exige(await esperar(tope: 2) { m.teselas.isEmpty } != nil, "elegidas: en Darkroom quedan \(m.teselas.count) en la memoria")
        m.espacio = .studio
        exige(await esperar(tope: 12) { m.elegidasALaVista.count == 12 && todas.allSatisfy { m.teselas[$0]?.imagen != nil } } != nil, "elegidas: al volver de Darkroom no están las doce")
        m.soltarElegida(todas[11])
        exige(await esperar(tope: 5) { m.seleccion == todas[10] && m.editada != nil } != nil && m.elegidasALaVista.count == 11 && m.fotos.contains { $0.id == todas[11] },
              "elegidas: quitar una de las elegidas no pasa a la de al lado, o la quita de la biblioteca")
        tecla("\u{1B}", 53, w)
        await finDeEvento("Esc en las elegidas")
        try? await Task.sleep(for: .milliseconds(400))
        exige(!m.viendoElegidas && m.teselas.isEmpty && m.elegidas.count == 11, "elegidas, Esc: no vuelve a la rejilla con las suyas elegidas")
        paso("ver_elegidas_t087", ["doce_ms": ms, "memoria_mb": Int(mas), "memoria_al_salir_mb": Int(memoria() - antes)])
        // Entrar y salir muchas veces no va dejando nada.
        m.elegidas = Set(todas)
        var trasSalir: [Int] = []
        for _ in 1...8 {
            m.alternarElegidas()
            _ = await esperar(tope: 12) { todas.allSatisfy { m.teselas[$0]?.imagen != nil } }
            m.alternarElegidas()
            _ = await esperar(tope: 2) { m.teselas.isEmpty }
            try? await Task.sleep(for: .milliseconds(150))
            trasSalir.append(Int(memoria() - antes))
        }
        paso("elegidas_memoria_t087", ["mb_tras_cada_salida": trasSalir])
        exige(trasSalir[7] - trasSalir[2] <= 60, "elegidas: cada vez que se entra y se sale queda algo: \(trasSalir) MB")
        // Con una sola elegida se acaba solo.
        m.alternarElegidas()
        exige(m.viendoElegidas, "elegidas: no vuelve a entrar")
        await m.pulsar(todas[0], [])
        exige(!m.viendoElegidas, "elegidas: con una sola sigue en grande")
    }
}
