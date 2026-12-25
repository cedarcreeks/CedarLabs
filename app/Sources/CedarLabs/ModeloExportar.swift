import AppKit
import CedarKit
import Foundation

/// La hoja de exportar (I13.4, X6): las recetas (las de fábrica de Lightcraft y las propias), la elegida con sus campos
/// editables, y qué se exporta y adónde.
struct BorradorExportacion: Equatable {
    /// Las de fábrica y después las propias, en el orden de la biblioteca.
    var recetas: [RecetaExportacion]
    /// La elegida, en `recetas`.
    var elegida: Int
    /// Los campos que se exportan: los de la receta elegida, cambiados o no.
    var campos: CamposExportacion
    /// Los de la receta tal como está guardada: si `campos` difiere, la hoja lo dice.
    var camposDeLaReceta: CamposExportacion
    /// El nombre para guardar como propia o renombrar la elegida.
    var nombre = ""
    /// Exportar sólo la activa o las elegidas en Studio.
    var soloLaActiva: Bool
    var conflicto: Conflicto = .numerar
    /// Cuántas de las elegidas llevan alguna sección apagada (T083).
    var conApagadas = 0
    /// Lo que el motor o la biblioteca no aceptaron.
    var error: String?
    /// Lo tecleado en las medidas del tamaño mientras no se cambie de receta: el campo se lee en cada pulsación (con coma
    /// o punto decimal), así que lo que se ve es lo que se exporta aunque no se salga del campo; `nil`, el valor del campo.
    var valorTexto: String?
    var altoTexto: String?

    var receta: RecetaExportacion { recetas[elegida] }
    var cambiada: Bool { campos != camposDeLaReceta }
    /// Lo que el motor no acepta de los campos tal como están (una ficha que no sabe llenar, X8), o `nil`: la hoja lo
    /// dice mientras se escribe y no deja exportar.
    var errorDeCampos: String? {
        do { _ = try completarReceta(campos.parametros); return nil } catch {
            // Con el nombre del campo como se ve en la hoja, sin el tipo de error ni la clave de Lightcraft.
            var s = "\(error)"
            for prefijo in ["receta de exportación: "] where s.hasPrefix(prefijo) { s.removeFirst(prefijo.count) }
            return s.replacingOccurrences(of: "«naming»: ", with: "Nombre: ").replacingOccurrences(of: "«subfolder»: ", with: "Subcarpeta: ")
        }
    }
    /// La receta que se exporta: la elegida con los campos de la hoja.
    var recetaParaExportar: RecetaExportacion { RecetaExportacion(nombre: receta.nombre, parametros: campos.parametros) }
}

/// Un lote que se exporta: el progreso que escribe el motor y la cancelación (I13.4, X6).
struct LoteEnCurso {
    let progreso: Progreso
    let cancelacion: Cancelacion
    /// `nil`: cada foto junto a su original (X8).
    let carpeta: URL?
    /// Para qué se revelan, si no es para dejar los ficheros en una carpeta («la hoja de contactos», T077).
    var para: String?
    var total: Int
    /// Cuántas llevan alguna sección apagada (T083).
    var conApagadas = 0

    /// Lo que se lee al lado de la barra.
    func texto(hechas: Int) -> String {
        if let para { return "Revelando \(hechas) de \(total) para \(para)" }
        let sin = conApagadas == 0 ? "" : " · \(conApagadas) sin alguna sección, que está apagada"
        return "Exportando \(hechas) de \(total) " + (carpeta.map { "a «\($0.lastPathComponent)»" } ?? "junto a cada original") + sin
    }
}

extension Modelo {
    /// Abre la hoja con la última receta usada (o la primera de fábrica) y, si hay varias elegidas, para exportarlas.
    func abrirHojaExportar() {
        guard let b = biblioteca, hayFoto else { return }
        do {
            let recetas = try b.recetasExportacionDeFabrica() + b.recetasExportacion()
            let i = recetas.firstIndex { $0.nombre == exportacionRecordada?.receta } ?? 0
            let c = try CamposExportacion(receta: recetas[i])
            hojaExportar = BorradorExportacion(recetas: recetas, elegida: i, campos: c, camposDeLaReceta: c,
                                               nombre: recetas[i].deFabrica ? "" : recetas[i].nombre,
                                               soloLaActiva: fotosElegidas.count <= 1,
                                               conApagadas: fotosElegidas.count { (try? documento(para: $0))?.conAlgoApagado == true })
        } catch { aviso = "No se pudieron leer las recetas de exportación: \(error)" }
    }

    /// Elige otra receta: sus campos sustituyen a los de la hoja.
    func elegirRecetaExportacion(_ i: Int) {
        guard var h = hojaExportar, h.recetas.indices.contains(i) else { return }
        do {
            let c = try CamposExportacion(receta: h.recetas[i])
            h.elegida = i
            h.campos = c
            h.camposDeLaReceta = c
            h.nombre = h.recetas[i].deFabrica ? "" : h.recetas[i].nombre
            h.error = nil
            h.valorTexto = nil
            h.altoTexto = nil
        } catch { h.error = frase(error) }
        hojaExportar = h
    }

    /// Guarda los campos de la hoja como una receta propia con el nombre de la hoja, y la deja elegida.
    func guardarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca else { return }
        do {
            let nueva = try b.crearRecetaExportacion(h.nombre.trimmingCharacters(in: .whitespaces), parametros: h.campos.parametros)
            try recargarRecetas(&h, eligiendo: nueva.id)
        } catch { h.error = frase(error) }
        hojaExportar = h
    }

    /// Cambia el nombre de la receta propia elegida por el de la hoja.
    func renombrarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca, let id = h.receta.id else { return }
        do {
            _ = try b.renombrarRecetaExportacion(id, a: h.nombre.trimmingCharacters(in: .whitespaces))
            try recargarRecetas(&h, eligiendo: id)
        } catch { h.error = frase(error) }
        hojaExportar = h
    }

    /// Borra la receta propia elegida (sólo la receta: nada de lo exportado con ella) y elige la primera.
    func borrarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca, let id = h.receta.id else { return }
        do {
            try b.borrarRecetaExportacion(id)
            try recargarRecetas(&h, eligiendo: nil)
        } catch { h.error = frase(error) }
        hojaExportar = h
    }

    private func recargarRecetas(_ h: inout BorradorExportacion, eligiendo id: Int64?) throws {
        guard let b = biblioteca else { return }
        h.recetas = try b.recetasExportacionDeFabrica() + b.recetasExportacion()
        let i = id.flatMap { id in h.recetas.firstIndex { $0.id == id } } ?? 0
        let c = try CamposExportacion(receta: h.recetas[i])
        h.elegida = i
        h.camposDeLaReceta = c
        // Guardar o renombrar no cambia los campos de la hoja; borrar elige otra receta y toma los suyos.
        if id == nil { h.campos = c; h.valorTexto = nil; h.altoTexto = nil }
        h.nombre = h.recetas[i].deFabrica ? "" : h.recetas[i].nombre
        h.error = nil
    }

    /// Pide la carpeta y exporta con la hoja; con «junto al original», exporta sin pedirla.
    func elegirCarpetaYExportar() {
        guard let h = hojaExportar, h.errorDeCampos == nil else { return }
        if h.campos.juntoAlOriginal {
            Task { await exportarDesdeHoja(a: nil) }
            return
        }
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        p.canCreateDirectories = true
        p.prompt = "Exportar aquí"
        if let c = exportacionRecordada?.carpeta { p.directoryURL = URL(fileURLWithPath: c) }
        guard p.runModal() == .OK, let url = p.url else { return }
        Task { await exportarDesdeHoja(a: url) }
    }

    /// Exporta con la receta de la hoja (con sus cambios) la activa o las elegidas a `carpeta` (`nil`, junto a cada
    /// original), y cierra la hoja.
    func exportarDesdeHoja(a carpeta: URL?) async {
        guard let h = hojaExportar else { return }
        let fotos = h.soloLaActiva ? (fotoSeleccionada.map { [$0] } ?? []) : fotosElegidas
        hojaExportar = nil
        recordarExportacion(UltimaExportacion(receta: h.receta.nombre, cambiada: h.cambiada, campos: h.campos,
                                              carpeta: carpeta?.path ?? exportacionRecordada?.carpeta, conflicto: h.conflicto))
        await exportarLote(fotos, receta: h.recetaParaExportar, a: carpeta, conflicto: h.conflicto)
    }

    /// Lee cómo se exportó la última vez con esta biblioteca; si no se entiende, lo dice.
    func leerUltimaExportacion() {
        guard let b = biblioteca else { return }
        do { exportacionRecordada = try UltimaExportacion.leer(biblioteca: b.ruta) } catch {
            aviso = "No se pudo leer cómo exportaste la última vez (se empieza de cero): \(error.localizedDescription)"
        }
    }

    private func recordarExportacion(_ u: UltimaExportacion) {
        exportacionRecordada = u
        guard let b = biblioteca else { return }
        // Que no se recuerde para la próxima no para la exportación: el aviso del lote manda sobre éste.
        do { try u.guardar(biblioteca: b.ruta) } catch { aviso = "La próxima vez no se recordará esta exportación: \(error.localizedDescription)" }
    }

    /// Exporta las elegidas como la última vez, sin abrir la hoja (T025): los mismos campos, la misma carpeta y la misma regla
    /// si ya existe. Si su carpeta no está, lo dice y no exporta.
    func exportarComoLaUltimaVez() async {
        guard let u = exportacionRecordada, hayFoto, lote == nil else { return }
        if let i = u.impedimento {
            aviso = "\(i)\n\nNo se exportó nada. Con «Exportar…» eliges otra."
            return
        }
        await exportarLote(fotosElegidas, receta: RecetaExportacion(nombre: u.receta, parametros: u.parametros),
                           a: u.juntoAlOriginal ? nil : u.carpeta.map { URL(fileURLWithPath: $0) }, conflicto: u.conflicto)
    }

    /// El título de la orden del menú, con lo que va a hacer.
    var tituloComoLaUltimaVez: String { "Exportar como la última vez" + (exportacionRecordada.map { " (\($0.descripcion))" } ?? "") }

    /// Exporta las fotos con una receta a una carpeta (o junto a cada original, `carpeta` `nil`, si la receta lo dice), en
    /// un lote del motor (X5, X8): la activa, con su documento de la pantalla; las demás, con el de su versión actual; y
    /// cada una con su carrete, para las fichas del nombre. Nunca sobre un original de la biblioteca. Mientras dura, `lote`
    /// lleva el progreso; al acabar, `ultimoLote` el informe, y si alguna no salió, un aviso que dice cuál y por qué.
    func exportarLote(_ fotos: [Foto], receta: RecetaExportacion, a carpeta: URL?, conflicto: Conflicto = .numerar,
                      hora: String? = nil) async {
        guard let inf = await correrLote(fotos, receta: receta, a: carpeta, conflicto: conflicto, hora: hora) else { return }
        ultimoLote = inf
        if let s = resumenDeLote(inf) { aviso = s }
    }

    /// Con el que sale una foto: la activa, con el de la pantalla.
    private func documento(para f: Foto) throws -> Documento { f.id == seleccion ? documento : try documentoDe(f.id) }

    /// Corre un lote con su progreso y devuelve su informe; `nil` si no se pudo ni empezar (lo dice en un aviso) o ya hay otro.
    /// Con `parte`, es un trozo de algo más grande: cuántas iban antes y cuántas son en total.
    private func correrLote(_ fotos: [Foto], receta: RecetaExportacion, a carpeta: URL?, conflicto: Conflicto = .numerar,
                            hora: String? = nil, para: String? = nil, parte: (antes: Int, total: Int)? = nil,
                            cancelacion: Cancelacion = Cancelacion()) async -> InformeLote? {
        guard lote == nil, !fotos.isEmpty, let b = biblioteca else { return nil }
        var items: [(original: String, documento: any DocumentoMotor)] = []
        var carretesDeFotos: [CarreteDeFoto?] = []
        let rollos: [Int64: Carrete]
        do {
            rollos = Dictionary(try b.carretes().map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        } catch {
            aviso = "No se exportó: no se pudieron leer los carretes: \(error)"
            return nil
        }
        for f in fotos {
            do {
                items.append((f.path, try documento(para: f)))
            } catch {
                aviso = "No se exportó: no se pudo leer el revelado de \(f.nombre): \(error)"
                return nil
            }
            carretesDeFotos.append(f.roll_id.flatMap { rollos[$0] }.map {
                CarreteDeFoto(carrete: $0.name, fotograma: f.number.map(Int.init), emulsion: $0.emulsion ?? "")
            })
        }
        let proteger = self.fotos.map(\.path)
        let l = LoteEnCurso(progreso: Progreso(), cancelacion: cancelacion, carpeta: carpeta, para: para, total: parte?.total ?? items.count,
                             conApagadas: items.count { ($0.documento as? Documento)?.conAlgoApagado == true })
        let antes = parte?.antes ?? 0
        loteHechas = antes
        lote = l
        let lista = items
        let carretes = carretesDeFotos, escrito = fotos.map(\.escrito)
        // De fondo (T037, §18.2): el motor revela cada foto en su pool con QoS `utility`; este hilo sólo espera.
        let tarea = Task.detached(priority: .utility) {
            try CedarKit.exportarLote(lista, a: carpeta?.path, receta: receta, conflicto: conflicto, proteger: proteger,
                             carretes: carretes, datos: escrito, hora: hora, cancelacion: l.cancelacion, progreso: l.progreso)
        }
        // El progreso lo escribe el motor; aquí se lee hasta que acaba.
        let vigia = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                let h = antes + l.progreso.hechasYTotal.hechas
                if let self, self.loteHechas != h { self.loteHechas = h }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        defer { vigia.cancel(); lote = nil }
        do { return try await tarea.value } catch {
            aviso = "No se exportó: \(error)"
            return nil
        }
    }

    /// Cancela el lote en curso: no empieza ni escribe ninguna más; lo ya escrito queda entero.
    func cancelarLote() { lote?.cancelacion.cancelar() }

    /// El aviso de un lote: nada si salieron todas; si no, cuántas y por qué no salieron las demás.
    func resumenDeLote(_ inf: InformeLote) -> String? {
        var hechas = 0, omitidas: [String] = [], fallidas: [String] = [], canceladas = 0
        for e in inf.entradas {
            let nombre = (e.original as NSString).lastPathComponent
            switch e.resultado {
            case .exportada: hechas += 1
            case let .omitida(ruta): omitidas.append("\(nombre) (ya estaba \((ruta as NSString).lastPathComponent))")
            case let .fallida(mensaje, _): fallidas.append("\(nombre): \(mensaje)")
            case .cancelada: canceladas += 1
            }
        }
        if hechas == inf.entradas.count { return nil }
        var s = "Se exportaron \(hechas) de \(inf.entradas.count)."
        if !fallidas.isEmpty { s += "\n\nNo salieron:\n" + fallidas.joined(separator: "\n") }
        if !omitidas.isEmpty { s += "\n\nOmitidas:\n" + omitidas.joined(separator: "\n") }
        if canceladas > 0 { s += "\n\nCanceladas: \(canceladas)." }
        return s
    }

    /// La hoja de contactos de un carrete, por número de fotograma (T077).
    func pedirHojaDeContactos(_ c: Carrete) {
        pedirHojaDeContactos(fotos(deCarrete: c.id), titulo: c.name, datos: c.resumen)
    }

    /// Las elegidas si son varias; si no, el carrete de la activa.
    var fotosDeLaHojaDeContactos: (titulo: String, datos: String, fotos: [Foto])? {
        if fotosElegidas.count > 1 {
            let de = Set(fotosElegidas.map(\.roll_id))
            // Todas del mismo carrete: la hoja lleva su nombre y sus datos.
            if de.count == 1, let c = carretes.first(where: { $0.id == de.first ?? nil }) { return (c.name, c.resumen, fotosElegidas) }
            return ("\(fotosElegidas.count) fotos", "", fotosElegidas)
        }
        return carretes.first { $0.id == fotoSeleccionada?.roll_id }.map { ($0.name, $0.resumen, fotos(deCarrete: $0.id)) }
    }

    /// Pregunta dónde guardar la hoja, la hace y la abre.
    func pedirHojaDeContactos(_ fotos: [Foto], titulo: String, datos: String) {
        guard !fotos.isEmpty, lote == nil else { return }
        let p = NSSavePanel()
        p.allowedContentTypes = [.pdf]
        p.nameFieldStringValue = titulo.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-") + " - contactos.pdf"
        p.prompt = "Guardar"
        guard p.runModal() == .OK, let u = p.url else { return }
        Task { if await hacerHojaDeContactos(fotos, titulo: titulo, datos: datos, en: u) { NSWorkspace.shared.open(u) } }
    }

    /// Revela las fotos en una carpeta temporal y compone la hoja en `destino`; `true` si salió. Una foto que no se pudo revelar
    /// deja su hueco y se dice; si se cancela, no queda ningún PDF.
    @discardableResult
    func hacerHojaDeContactos(_ fotos: [Foto], titulo: String, datos: String, en destino: URL, papel: CGSize? = nil) async -> Bool {
        let carpeta = FileManager.default.temporaryDirectory.appendingPathComponent("contactos-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: carpeta) }
        do {
            // Las que siguen con un revelado de 0.1, en su propio lote: sólo se exportan enteras.
            let antiguas = try fotos.indices.filter { if case .proceso1 = try documento(para: fotos[$0]) { true } else { false } }
            let demas = fotos.indices.filter { !antiguas.contains($0) }
            var salidas = [ResultadoLote?](repeating: nil, count: fotos.count), antes = 0
            let cancelacion = Cancelacion()  // la misma para los dos: cancelar entre uno y otro también para
            for (receta, suyas) in [(try HojaContactos.receta(), demas), (try HojaContactos.recetaAntigua(), antiguas)] where !suyas.isEmpty {
                guard let inf = await correrLote(suyas.map { fotos[$0] }, receta: receta, a: carpeta, para: "la hoja de contactos",
                                               parte: (antes, fotos.count), cancelacion: cancelacion), !inf.cancelado else { return false }
                antes += suyas.count
                for (i, e) in zip(suyas, inf.entradas) { salidas[i] = e.resultado }
            }
            let hoja = zip(fotos, salidas).map { f, r in
                var u: URL?
                if case let .exportada(r)? = r { u = URL(fileURLWithPath: r.path) }
                return HojaContactos.Foto(imagen: u, pie: f.number.map(String.init) ?? f.nombre)
            }
            let tamano = papel ?? NSPrintInfo.shared.paperSize
            // Siempre vertical: es como se guarda con las tiras.
            let vertical = CGSize(width: min(tamano.width, tamano.height), height: max(tamano.width, tamano.height))
            try await Task.detached(priority: .userInitiated) {
                try HojaContactos.escribir(titulo: titulo, datos: datos, fotos: hoja, papel: vertical, en: destino)
            }.value
            let faltan = zip(fotos, salidas).compactMap { f, r -> String? in
                if case let .fallida(m, _)? = r { return "\(f.nombre): \(m)" }
                return nil
            }
            if !faltan.isEmpty { aviso = "La hoja de contactos se hizo, pero falta alguna foto (sale su hueco):\n" + faltan.joined(separator: "\n") }
            return true
        } catch {
            aviso = "No se hizo la hoja de contactos: \(error)"
            return false
        }
    }
}
