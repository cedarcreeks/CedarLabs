import CedarKit
import Foundation

/// Lo que edita la hoja «Recetas de revelado…»: la receta elegida, lo que hay en sus campos y el error, dentro de la hoja.
struct BorradorRecetas: Equatable {
    var elegida: Int64?
    var nombre = ""
    var carpeta = ""
    var error: String?
    /// Cómo era antes de ponerla al día (T026): se puede volver mientras siga elegida.
    var anterior: DocumentoRevelado?
    var dicho: String?
}

/// Las recetas de revelado propias (I13.4, X7, DT041): los grupos elegidos de la foto activa (los de D3), guardados en la
/// biblioteca; aplicar una es pegar esos grupos desde el revelado guardado, igual que pegar desde la foto de la que salió.
extension Modelo {
    var puedeGuardarReceta: Bool { hayFoto && esRevelado }

    /// Abre la hoja de grupos de D3 en modo «Guardar como receta», con los grupos que estén marcados y sin nombre.
    func pedirGuardarReceta() {
        guard puedeGuardarReceta else { return }
        guardandoReceta = true
        nombreReceta = ""
        errorReceta = nil
        eligiendoGrupos = true
    }

    /// Guarda el revelado de la foto activa con los grupos marcados. Un error (nombre repetido o vacío) se queda en la hoja.
    func guardarRecetaRevelado() {
        guard hayFoto, case let .proceso2(r) = documento, let b = biblioteca else { return }
        let grupos = Modelo.grupos.map(\.id).filter(gruposElegidos.contains)
        do {
            _ = try b.crearRecetaRevelado(nombreReceta.trimmingCharacters(in: .whitespaces), documento: r, grupos: grupos)
            recargarRecetasRevelado()
            cerrarHojaGrupos()
        } catch { errorReceta = frase(error) }
    }

    func recargarRecetasRevelado() {
        guard let b = biblioteca else { return }
        do { recetasRevelado = try b.recetasRevelado() } catch { aviso = "No se pudieron leer las recetas de revelado: \(error)" }
    }

    /// El título del submenú: dice a cuántas fotos se aplica.
    var tituloAplicarReceta: String {
        fotosElegidas.count > 1 ? "Aplicar una receta a las \(fotosElegidas.count) elegidas" : "Aplicar una receta"
    }

    /// Lo que queda en una foto al aplicarle la receta: sus grupos pegados desde el revelado guardado (el `pegando` de D3);
    /// una receta sin grupos (de 0.1) es el documento entero, sólo entre documentos del mismo proceso.
    func conLoDe(_ receta: Documento, _ grupos: [String]?, _ destino: Documento) throws -> (Documento, Bool) {
        switch (destino, receta, grupos) {
        case let (.proceso2(d), .proceso2(o), g?):
            let r = try d.pegando(o, grupos: g)
            return (.proceso2(r.documento), r.conversionSinPegar)
        case (.proceso1, .proceso1, nil), (.proceso2, .proceso2, nil):
            return (receta, false)
        default:
            throw CedarError(codigo: 5, mensaje: "es de \(receta.etiqueta) y la foto está en \(destino.etiqueta)")
        }
    }

    /// Aplica una receta a la activa, o a las elegidas si hay más de una, en un paso de deshacer. Con una, como pegar (el
    /// deshacer de la foto); con varias, como sincronizar (el de la biblioteca, que no se pierde al cambiar de foto), y la
    /// activa, si es una de ellas, se relee.
    func aplicarRecetaRevelado(_ receta: RecetaRevelado) {
        guard let b = biblioteca, hayFoto else { return }
        let origen: Documento
        do { origen = try b.documentoDeReceta(receta.id) } catch {
            aviso = "No se pudo leer la receta «\(receta.nombre)»: \(error)"
            return
        }
        let nombre = "Receta: \(receta.nombre)"
        let destinos = fotosElegidas
        guard destinos.count > 1 else {
            do {
                let antes = revelado
                let (d, sinConv) = try conLoDe(origen, receta.grupos, documento)
                confirmar(d, desde: documento, nombre: nombre)
                // Con una foto, la cantidad se ofrece como la de un preset (X9, DT043); una receta de 0.1 no la tiene, y si la
                // biblioteca no aceptó el cambio (`confirmar` volvió al anterior), no hay cantidad que ofrecer.
                if case let .proceso2(o) = origen, let g = receta.grupos, let a = antes, let s = seleccion, documento == d {
                    ofrecerCantidad(PresetAplicado(id: "receta-\(receta.id)", nombre: receta.nombre, receta: RecetaConCantidad(revelado: o, grupos: g),
                                                   foto: s, cantidad: 100, antes: a, despues: d))
                } else {
                    ofrecerCantidad(nil)
                }
                if sinConv {
                    aviso = "\(GrupoAjustes.delNegativo(receta.grupos ?? [])) de la receta no se pegó: sólo se pega entre fotos del mismo material. Lo demás, sí."
                }
            } catch { aviso = "No se aplicó «\(receta.nombre)»: \(error)" }
            return
        }
        pegarEnVarias(origen, receta.grupos, en: destinos, nombre: nombre, verbo: "aplicó")
    }

    /// Lo de `origen` (sus `grupos`, o entero si es de 0.1) en cada foto, en un paso de deshacer que no se pierde al cambiar de foto.
    /// Una receta, o lo de la foto anterior (T085).
    func pegarEnVarias(_ origen: Documento, _ grupos: [String]?, en destinos: [Foto], nombre: String, verbo: String) {
        guard let b = biblioteca else { return }
        acabarPulsacion()
        var informe = InformeSincronizacion(delNegativo: GrupoAjustes.delNegativo(grupos ?? [])), cambios: [CambioSincronizado] = []
        for f in destinos {
            do {
                let antes = try documentoDe(f.id)
                if case .proceso1 = antes, grupos != nil {
                    informe.de01.append(f.nombre)
                    continue
                }
                let (despues, sinConv) = try conLoDe(origen, grupos, antes)
                if sinConv { informe.sinConversion.append(f.nombre) }
                guard despues != antes else { continue }
                cambios.append(try guardarEnVarias(f, antes, despues, &informe, en: b, paso: nombre))
            } catch { informe.fallos.append("\(f.nombre): \(error)") }
        }
        if let s = seleccion, informe.cambiadas.contains(s) { releerDocumento() }
        recargarBiblioteca()
        rehacerMiniaturas(cambios.map(\.foto))
        if !cambios.isEmpty { registrarSincronizacion(cambios, haciaAtras: true, nombre: nombre) }
        ultimaSincronizacion = informe
        avisarSincronizacion(informe, verbo, nombre)
    }

    // MARK: Favoritas (I13.4, X9, DT043): salen primero; marcarlas no cambia ninguna foto ni deja un paso de deshacer.

    /// Las recetas favoritas, por nombre.
    var recetasFavoritas: [RecetaRevelado] { recetasRevelado.filter(\.favorita) }

    func alternarFavoritaReceta(_ r: RecetaRevelado) {
        guard let b = biblioteca else { return }
        do {
            _ = try b.marcarRecetaFavorita(r.id, !r.favorita)
            recetasRevelado = try b.recetasRevelado()
        } catch { aviso = "No se pudo marcar «\(r.nombre)» como favorita: \(error)" }
    }

    func alternarFavoritoPreset(_ id: String) {
        guard let b = biblioteca else { return }
        do { presetsFavoritos = try b.marcarPresetFavorito(id, !presetsFavoritos.contains(id)) } catch {
            aviso = "No se pudo marcar el preset como favorito: \(error)"
        }
    }

    // MARK: La hoja «Recetas de revelado…»: nombre, carpeta, ponerla al día y borrar

    func abrirHojaRecetas() {
        recargarRecetasRevelado()
        hojaRecetas = BorradorRecetas()
        elegirRecetaRevelado(recetasRevelado.first?.id)
    }

    func elegirRecetaRevelado(_ id: Int64?) {
        guard var h = hojaRecetas else { return }
        let r = recetasRevelado.first { $0.id == id }
        h = BorradorRecetas(elegida: id, nombre: r?.nombre ?? "", carpeta: r?.carpeta ?? "")
        hojaRecetas = h
    }

    /// Las carpetas que ya hay, para elegir una sin escribirla.
    var carpetasDeRecetas: [String] { RecetaRevelado.porCarpetas(recetasRevelado).compactMap(\.carpeta) }

    /// La elegida, si se puede poner al día con la foto abierta. Una de 0.1 no dice qué grupos lleva.
    var recetaQueSePoneAlDia: RecetaRevelado? {
        guard hayFoto, esRevelado, let r = recetasRevelado.first(where: { $0.id == hojaRecetas?.elegida }), r.grupos != nil else { return nil }
        return r
    }

    /// Guarda en la receta elegida lo que lleva ahora la foto en sus mismos grupos (T026, DT143). Las fotos no cambian. Con una de
    /// otro material, la conversión del negativo se queda como estaba, igual que al pegar.
    func ponerAlDiaReceta() {
        guard var h = hojaRecetas, let b = biblioteca, let r = recetaQueSePoneAlDia, let g = r.grupos else { return }
        do {
            let vieja = try b.documentoDeReceta(r.id)
            let (nueva, sinConv) = try conLoDe(documento, g, vieja)
            let foto = fotos.first { $0.id == seleccion }?.nombre ?? "la foto"
            (h.error, h.dicho) = (nil, nueva == vieja ? "Ya era igual que «\(foto)»." : "Puesta al día con «\(foto)».")
            if nueva != vieja, case let .proceso2(n) = nueva, case let .proceso2(v) = vieja {
                _ = try b.cambiarRecetaRevelado(r.id, documento: n)
                h.anterior = h.anterior ?? v
            }
            if sinConv { h.dicho? += " \(GrupoAjustes.delNegativo(g)) se queda como estaba: la foto es de otro material." }
        } catch { h.error = frase(error) }
        hojaRecetas = h
    }

    func volverALaRecetaDeAntes() {
        guard var h = hojaRecetas, let b = biblioteca, let id = h.elegida, let a = h.anterior else { return }
        do {
            _ = try b.cambiarRecetaRevelado(id, documento: a)
            (h.anterior, h.dicho, h.error) = (nil, "Vuelve a ser como era.", nil)
        } catch { h.error = frase(error) }
        hojaRecetas = h
    }

    /// Guarda el nombre y la carpeta. Con un nombre que no vale, tampoco se mueve.
    func guardarHojaReceta() {
        guard var h = hojaRecetas, let b = biblioteca, let id = h.elegida else { return }
        do {
            _ = try b.renombrarRecetaRevelado(id, a: h.nombre.trimmingCharacters(in: .whitespaces))
            _ = try b.moverRecetaRevelado(id, a: h.carpeta)
            recargarRecetasRevelado()
            elegirRecetaRevelado(id)
            hojaRecetas?.anterior = h.anterior
            hojaRecetas?.dicho = h.dicho
        } catch {
            h.error = frase(error)
            hojaRecetas = h
        }
    }

    /// Borra la receta elegida (sólo la receta: las fotos a las que se aplicó no cambian) y elige la primera que quede.
    func borrarRecetaRevelado() {
        guard var h = hojaRecetas, let b = biblioteca, let id = h.elegida else { return }
        do {
            try b.borrarRecetaRevelado(id)
            recargarRecetasRevelado()
            elegirRecetaRevelado(recetasRevelado.first?.id)
        } catch {
            h.error = frase(error)
            hojaRecetas = h
        }
    }

    /// Los grupos de una receta, con sus nombres en español; «el documento entero» en una de 0.1.
    func gruposDeReceta(_ r: RecetaRevelado) -> String {
        guard let g = r.grupos else { return "el documento entero" }
        return g.map { id in Modelo.grupos.first { $0.id == id }?.nombre ?? id }.joined(separator: ", ")
    }
}
