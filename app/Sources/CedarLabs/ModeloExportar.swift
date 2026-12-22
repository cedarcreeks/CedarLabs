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
            var s = (error as? CedarError)?.mensaje ?? "\(error)"
            for prefijo in ["documento de edición no válido: ", "receta de exportación: "] where s.hasPrefix(prefijo) {
                s.removeFirst(prefijo.count)
            }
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
    var total: Int
}

extension Modelo {
    /// Abre la hoja con la última receta usada (o la primera de fábrica) y, si hay varias elegidas, para exportarlas.
    func abrirHojaExportar() {
        guard let b = biblioteca, hayFoto else { return }
        do {
            let recetas = try b.recetasExportacionDeFabrica() + b.recetasExportacion()
            let i = recetas.firstIndex { $0.nombre == ultimaRecetaExportacion } ?? 0
            let c = try CamposExportacion(receta: recetas[i])
            hojaExportar = BorradorExportacion(recetas: recetas, elegida: i, campos: c, camposDeLaReceta: c,
                                               nombre: recetas[i].deFabrica ? "" : recetas[i].nombre,
                                               soloLaActiva: fotosElegidas.count <= 1)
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
        } catch { h.error = "\(error)" }
        hojaExportar = h
    }

    /// Guarda los campos de la hoja como una receta propia con el nombre de la hoja, y la deja elegida.
    func guardarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca else { return }
        do {
            let nueva = try b.crearRecetaExportacion(h.nombre.trimmingCharacters(in: .whitespaces), parametros: h.campos.parametros)
            try recargarRecetas(&h, eligiendo: nueva.id)
        } catch { h.error = "\(error)" }
        hojaExportar = h
    }

    /// Cambia el nombre de la receta propia elegida por el de la hoja.
    func renombrarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca, let id = h.receta.id else { return }
        do {
            _ = try b.renombrarRecetaExportacion(id, a: h.nombre.trimmingCharacters(in: .whitespaces))
            try recargarRecetas(&h, eligiendo: id)
        } catch { h.error = "\(error)" }
        hojaExportar = h
    }

    /// Borra la receta propia elegida (sólo la receta: nada de lo exportado con ella) y elige la primera.
    func borrarRecetaExportacion() {
        guard var h = hojaExportar, let b = biblioteca, let id = h.receta.id else { return }
        do {
            try b.borrarRecetaExportacion(id)
            try recargarRecetas(&h, eligiendo: nil)
        } catch { h.error = "\(error)" }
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
        if let u = ultimaCarpetaExportacion { p.directoryURL = u }
        guard p.runModal() == .OK, let url = p.url else { return }
        Task { await exportarDesdeHoja(a: url) }
    }

    /// Exporta con la receta de la hoja (con sus cambios) la activa o las elegidas a `carpeta` (`nil`, junto a cada
    /// original), y cierra la hoja.
    func exportarDesdeHoja(a carpeta: URL?) async {
        guard let h = hojaExportar else { return }
        let fotos = h.soloLaActiva ? (fotoSeleccionada.map { [$0] } ?? []) : fotosElegidas
        hojaExportar = nil
        ultimaRecetaExportacion = h.receta.nombre
        if let carpeta { ultimaCarpetaExportacion = carpeta }
        await exportarLote(fotos, receta: h.recetaParaExportar, a: carpeta, conflicto: h.conflicto)
    }

    /// Exporta las fotos con una receta a una carpeta (o junto a cada original, `carpeta` `nil`, si la receta lo dice), en
    /// un lote del motor (X5, X8): la activa, con su documento de la pantalla; las demás, con el de su versión actual; y
    /// cada una con su carrete, para las fichas del nombre. Nunca sobre un original de la biblioteca. Mientras dura, `lote`
    /// lleva el progreso; al acabar, `ultimoLote` el informe, y si alguna no salió, un aviso que dice cuál y por qué.
    func exportarLote(_ fotos: [Foto], receta: RecetaExportacion, a carpeta: URL?, conflicto: Conflicto = .numerar,
                      hora: String? = nil) async {
        guard lote == nil, !fotos.isEmpty, let b = biblioteca else { return }
        var items: [(original: String, documento: any DocumentoMotor)] = []
        var carretesDeFotos: [CarreteDeFoto?] = []
        let rollos: [Int64: Carrete]
        do {
            rollos = Dictionary(try b.carretes().map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        } catch {
            aviso = "No se exportó: no se pudieron leer los carretes: \(error)"
            return
        }
        for f in fotos {
            do {
                items.append((f.path, f.id == seleccion ? documento : try documentoDe(f.id)))
            } catch {
                aviso = "No se exportó: no se pudo leer el revelado de \(f.nombre): \(error)"
                return
            }
            carretesDeFotos.append(f.roll_id.flatMap { rollos[$0] }.map {
                CarreteDeFoto(carrete: $0.name, fotograma: f.number.map(Int.init), emulsion: $0.emulsion ?? "")
            })
        }
        let proteger = self.fotos.map(\.path)
        let l = LoteEnCurso(progreso: Progreso(), cancelacion: Cancelacion(), carpeta: carpeta, total: items.count)
        loteHechas = 0
        lote = l
        let lista = items
        let carretes = carretesDeFotos
        // De fondo (T037, §18.2): el motor revela cada foto en su pool con QoS `utility`; este hilo sólo espera.
        let tarea = Task.detached(priority: .utility) {
            try CedarKit.exportarLote(lista, a: carpeta?.path, receta: receta, conflicto: conflicto, proteger: proteger,
                             carretes: carretes, hora: hora, cancelacion: l.cancelacion, progreso: l.progreso)
        }
        // El progreso lo escribe el motor; aquí se lee hasta que acaba.
        let vigia = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                let h = l.progreso.hechasYTotal.hechas
                if let self, self.loteHechas != h { self.loteHechas = h }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        defer { vigia.cancel(); lote = nil }
        do {
            let inf = try await tarea.value
            ultimoLote = inf
            if let s = resumenDeLote(inf) { aviso = s }
        } catch { aviso = "No se exportó: \(error)" }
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
}
