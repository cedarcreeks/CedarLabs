import CedarKit
import Foundation

/// La geometría de la foto (I13.5, G4, DT048), como el panel de recorte y la sección «Geometry» de Lightcraft: el «Auto» del
/// ángulo y la herramienta de enderezar (arrastrar a lo largo del horizonte; doble clic, «Auto»), la perspectiva automática
/// (`geometry.upright`: nivelar, vertical, completa o automática, con la nota de lo que no pudo hacer) y «Restringir al
/// recorte». Los deslizadores de `geometry.*` van por la frontera del recorte (`develop.set`, con el tamaño de la foto),
/// porque con «Restringir al recorte» lo reencajan, como el `set_develop` de Lightcraft.
extension Modelo {
    /// Los controles que el motor pide aplicar por la frontera del recorte (los de la sección «Geometría»).
    var controlesPorElRecorte: Set<String> {
        Set(secciones.filter { $0.porElRecorte == true }.flatMap { $0.controles.map(\.id) })
    }

    /// El documento con un control del inspector cambiado: por la frontera del recorte si es de la geometría, y si no, por
    /// `edit_set`.
    func fijando(_ r: DocumentoRevelado, _ c: ControlInspector, _ valor: Double) throws -> DocumentoRevelado {
        if esDeMascara(c.id) {
            guard let i = info, let x = mascaraElegida else { throw CedarError(codigo: 5, mensaje: "Sin máscara elegida") }
            return try r.fijandoEnMascara(c.id, valor, mascara: x, ancho: i.width, alto: i.height)
        }
        guard controlesPorElRecorte.contains(c.id) else { return try r.fijando(c.id, valor) }
        guard let i = info else { throw CedarError(codigo: 5, mensaje: "Sin foto: la geometría necesita su tamaño") }
        return try r.recortando("develop.set", try Modelo.json(["control": c.id, "value": valor]), ancho: i.width, alto: i.height)
    }

    /// El botón «Enderezar»: abre la herramienta de enderezar, y con ella la de recorte (que, al abrirse, cierra la de
    /// enderezar: por eso va primero).
    func alternarHerramientaEnderezar(_ abrir: Bool) {
        if abrir { herramientaRecorte = true }
        herramientaEnderezar = abrir
    }

    /// «Restringir al recorte»: lo que deforme la foto encoge el recorte hasta que quepa sin bordes vacíos.
    func restringirAlRecorte(_ si: Bool) {
        ordenRecorte("develop.merge", ["settings": ["geometry": ["constrain_crop": si]]], nombre: "Restringir al recorte")
    }

    /// El «Auto» del ángulo: la inclinación de las líneas de la foto (hasta 5°, como Lightcraft), en un paso de deshacer. Sin
    /// líneas dominantes, no cambia nada y se dice.
    func autoEnderezar() {
        analizar(nombre: "Enderezar automáticamente") { s, r in
            let (d, a) = try s.autoEnderezar(r)
            return (d, a == nil ? "No hay horizonte ni verticales con que nivelar" : nil, a != nil)
        } alAcabar: { [weak self] aviso in
            self?.avisoRecorte = aviso
        }
    }

    /// Si se puede buscar el fotograma: es de un escaneo de un negativo.
    var puedeRecortarAlFotograma: Bool {
        esRevelado && (materialRevelado == "negative_colour" || materialRevelado == "negative_bw") && !analizandoGeometria
    }

    /// Recorta al fotograma el escaneo de un negativo con margen (T097), en un paso de deshacer. Si no lo ve con seguridad, no toca nada y
    /// dice por qué. Foto a foto, mirando cómo queda: su examen no llegó a lo pedido.
    /// El porqué sale en «Recortar»; `desdeElMenu`, también en un aviso, que esa sección puede no estar a la vista.
    func recortarAlFotograma(desdeElMenu: Bool = false) {
        guard puedeRecortarAlFotograma else { return }
        let antes = revelado
        analizar(nombre: "Recortar al fotograma") { s, r in
            let (d, motivo) = try s.recortarAlFotograma(r)
            let dicho = switch motivo {
            case nil: d == antes ? "Ya está recortada al fotograma" : nil as String?
            case .sinBase: "No se ve película sin exponer alrededor de la foto: se queda como estaba"
            case .sinBorde: "No hay borde que quitar"
            case .noCuadra: "No se ve con seguridad dónde acaba el fotograma de 35 mm: se queda como estaba"
            }
            return (d, dicho, motivo == nil && d != antes)
        } alAcabar: { [weak self] dicho in
            self?.avisoRecorte = dicho
            if let dicho, desdeElMenu { self?.aviso = dicho }
        }
    }

    /// La perspectiva automática en el modo `modo` (`off`, `auto`, `level`, `vertical`, `full`), en un paso de deshacer;
    /// también para «Actualizar» (el mismo modo, analizado otra vez). Si no pudo hacerse entera, la nota lo dice.
    func corregirPerspectiva(_ modo: String, nombre: String) {
        guard let id = seleccion else { return }
        analizar(nombre: "Perspectiva: \(nombre)") { s, r in
            let (d, nota) = try s.perspectiva(r, modo: modo)
            return (d, nota, true)
        } alAcabar: { [weak self] nota in
            self?.notaPerspectiva = nota.map { (foto: id, texto: $0) }
        }
    }

    /// La nota de la perspectiva de la foto que se ve, si la hay.
    var notaPerspectivaVisible: String? {
        guard let n = notaPerspectiva, n.foto == seleccion else { return nil }
        return n.texto
    }

    /// Analiza la foto fuera del hilo principal y confirma el documento en un paso de deshacer, si mientras tanto no cambió
    /// la foto ni el documento. `trabajo` devuelve el documento, un mensaje y si hay que confirmar.
    private func analizar(nombre: String,
                          _ trabajo: @escaping @Sendable (SesionMotor, DocumentoRevelado) throws -> (DocumentoRevelado, String?, Bool),
                          alAcabar: @escaping (String?) -> Void) {
        guard let r = revelado, let s = sesionMotor, let id = seleccion, !analizandoGeometria else { return }
        let anterior = documento
        analizandoGeometria = true
        Task {
            defer { analizandoGeometria = false }
            do {
                let (d, mensaje, confirmarlo) = try await Task.detached(priority: .userInitiated) { try trabajo(s, r) }.value
                guard seleccion == id, documento == anterior else { return }
                if confirmarlo { confirmar(.proceso2(d), desde: anterior, nombre: nombre) }
                alAcabar(mensaje)
            } catch { alAcabar("\(nombre): \(error)") }
        }
    }
}
