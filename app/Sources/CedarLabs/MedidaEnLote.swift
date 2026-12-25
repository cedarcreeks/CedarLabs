import CedarKit
import SwiftUI

/// Lo que se hace a varias fotos midiendo cada una: corregirlas como un laboratorio (DT086) o ponerles la luz, el balance o la mezcla
/// (T079). Se mide cada una como si estuviera abierta, y todas cambian en un solo paso de deshacer.
enum TareaEnLote: Equatable {
    case laboratorio
    case automatico(Automatico)
    /// La exposición de cada una, a la de ese revelado, que recogió esa luz (T085).
    case igualar(a: DocumentoRevelado, luz: Double)

    /// El nombre del paso de deshacer.
    var nombre: String {
        switch self {
        case .laboratorio: "Corregir como un laboratorio"
        case .automatico(.luz): "Luz automática"
        case .automatico(let q): q.nombre
        case .igualar: "Igualar la exposición"
        }
    }

    var haciendo: String {
        switch self {
        case .laboratorio: "Mirando los negativos"
        case .automatico: "Midiendo las fotos"
        case .igualar: "Leyendo los datos de las fotos"
        }
    }

    func admite(_ material: String) -> Bool {
        switch self {
        case .laboratorio: material == "negative_colour"
        case .automatico(let q): q.motivo(en: material) == nil
        case .igualar: !material.hasPrefix("negative")
        }
    }

    /// Cómo queda la foto de `ruta`: igual que estaba, si ya está bien.
    func cambiada(_ r: DocumentoRevelado, ruta: String) throws -> FotoCambiada {
        switch self {
        case .laboratorio:
            let s = try SesionMotor(ruta: ruta)
            return FotoCambiada(documento: try s.juzgarNegativo(r).propone ? try s.copiaDeLaboratorio(r) : r, tope: false)
        case .automatico(let q): return FotoCambiada(documento: try SesionMotor(ruta: ruta).automatico(q, en: r), tope: false)
        case .igualar(let a, let suLuz):
            guard let luz = try DatosDeLaToma.leer(ruta: ruta).luz else {
                throw CedarError(codigo: 0, mensaje: "No dicen con qué velocidad, diafragma e ISO se hicieron")
            }
            return try r.igualando(luz: luz, a: a, suLuz: suLuz)
        }
    }
}

/// Por dónde va.
struct MedidaEnLote {
    let tarea: TareaEnLote
    var miradas = 0
    let total: Int
    let trabajo: Task<Void, Never>
}

/// Lo que hizo en cada una, por nombre.
struct InformeDeMedida: Equatable {
    var tarea = TareaEnLote.laboratorio
    var cambiadas: [String] = []
    /// Ya estaban como las dejaría.
    var bien: [String] = []
    /// En el límite del deslizador: no cabía todo lo que hacía falta.
    var topes: [String] = []
    /// De un material en el que no se ofrece.
    var otroMaterial: [String] = []
    /// Las que seguían la interpretación de su carrete y ahora tienen la suya.
    var excepciones: [String] = []
    /// Alguien las cambió mientras se miraban: no se pisan.
    var tocadas: [String] = []
    /// Por qué no se pudieron medir, con las fotos de cada motivo.
    var fallos: [String: [String]] = [:]

    /// Sin nada que explicar: han cambiado todas.
    var limpio: Bool { !cambiadas.isEmpty && bien.isEmpty && topes.isEmpty && otroMaterial.isEmpty && excepciones.isEmpty && tocadas.isEmpty && fallos.isEmpty }

    var texto: String {
        func lista(_ n: [String]) -> String { n.count > 5 ? n.prefix(4).joined(separator: ", ") + " y \(n.count - 4) más" : n.joined(separator: ", ") }
        let lab = tarea == .laboratorio
        var l = [cambiadas.isEmpty ? (lab ? "No se corrigió ninguna." : "No cambió ninguna.")
            : "\(lab ? "Corregidas" : "Cambiadas"): \(cambiadas.count). «Edición ▸ Deshacer» las devuelve todas a la vez."]
        if !bien.isEmpty { l.append("\(lab ? "Ya salían bien" : "Ya estaban así"): \(lista(bien)).") }
        if !topes.isEmpty { l.append("En el límite de la exposición, y aún les falta: \(lista(topes)).") }
        if !otroMaterial.isEmpty { l.append("\(lab ? "No son negativos color" : "Ahí no se ofrece (negativos, o reveladas con 0.1)"): \(lista(otroMaterial)).") }
        for (motivo, fotos) in fallos.sorted(by: { $0.key < $1.key }) { l.append("\(motivo): \(lista(fotos)).") }
        if !tocadas.isEmpty { l.append("Cambiaron mientras tanto y no se tocaron: \(lista(tocadas)).") }
        if !excepciones.isEmpty { l.append("Seguían la interpretación de su carrete y ahora tienen la suya: \(lista(excepciones)).") }
        return l.joined(separator: "\n\n")
    }
}

extension Modelo {
    var tituloCorregirElegidas: String {
        fotosElegidas.count > 1 ? "Corregir las \(fotosElegidas.count) elegidas como un laboratorio" : "Corregir como un laboratorio"
    }

    var puedeCorregirElegidas: Bool {
        guard medidaEnLote == nil else { return false }
        return fotosElegidas.count > 1 || propuestaVigente
    }

    func corregirElegidasComoLaboratorio() {
        guard puedeCorregirElegidas else { return }
        let elegidas = fotosElegidas
        guard elegidas.count > 1 else { return corregirComoLaboratorio() }
        medirEnLote(.laboratorio, elegidas)
    }

    func medirEnLote(_ tarea: TareaEnLote, _ elegidas: [Foto]) {
        guard medidaEnLote == nil else { return }
        acabarPulsacion()
        ultimaMedidaEnLote = nil  // el de antes no es de este lote, y uno cancelado no deja ninguno
        medidaEnLote = MedidaEnLote(tarea: tarea, total: elegidas.count, trabajo: Task { await medir(tarea, elegidas) })
    }

    /// Lo deja como estaba: hasta el final no se guarda nada.
    func cancelarMedidaEnLote() { medidaEnLote?.trabajo.cancel() }

    private func medir(_ tarea: TareaEnLote, _ elegidas: [Foto]) async {
        defer { medidaEnLote = nil }
        var informe = InformeDeMedida(tarea: tarea), copias: [(foto: Foto, antes: Documento, despues: Documento)] = []
        for f in elegidas {
            if case let .proceso2(r)? = try? documentoDe(f.id), tarea.admite(r.material) {
                let ruta = f.path
                let copia = await Task.detached(priority: .userInitiated) { () -> Result<FotoCambiada, CedarError> in
                    do {
                        return .success(try tarea.cambiada(r, ruta: ruta))
                    } catch { return .failure(error as? CedarError ?? CedarError(codigo: 0, mensaje: "\(error)")) }
                }.value
                switch copia {
                case .success(let c):
                    if c.tope { informe.topes.append(f.nombre) }
                    if c.documento != r { copias.append((f, .proceso2(r), .proceso2(c.documento))) } else if !c.tope { informe.bien.append(f.nombre) }
                case .failure(let e): informe.fallos[frase(e), default: []].append(f.nombre)
                }
            } else { informe.otroMaterial.append(f.nombre) }
            if Task.isCancelled { return }
            medidaEnLote?.miradas += 1
        }
        aplicarCopias(copias, &informe)
        ultimaMedidaEnLote = informe
        // El técnico elige cuáles corrige y siempre lo cuenta; lo demás, si han cambiado todas, ya se ve.
        if tarea == .laboratorio || !informe.limpio { aviso = informe.texto }
    }

    private func aplicarCopias(_ copias: [(foto: Foto, antes: Documento, despues: Documento)], _ informe: inout InformeDeMedida) {
        guard let b = biblioteca else { return }
        var cambios: [CambioSincronizado] = []
        for c in copias {
            do {
                guard try documentoDe(c.foto.id) == c.antes else {
                    informe.tocadas.append(c.foto.nombre)
                    continue
                }
                // Una que sigue a su carrete no admite una interpretación distinta (DT023): pasa a tener la suya, y se dice.
                let separada = try b.guardarAparte(c.despues, en: c.foto, paso: informe.tarea.nombre)
                if separada { informe.excepciones.append(c.foto.nombre) }
                let version = try b.versiones(foto: c.foto.id).first(where: \.current)?.id
                cambios.append(CambioSincronizado(foto: c.foto.id, version: version, antes: c.antes, despues: c.despues, separada: separada))
                informe.cambiadas.append(c.foto.nombre)
            } catch { informe.fallos[frase(error), default: []].append(c.foto.nombre) }
        }
        guard !cambios.isEmpty else { return }
        recargarBiblioteca()
        if cambios.contains(where: { $0.foto == seleccion }) {
            releerVersiones()
            releerDocumento()
        }
        rehacerMiniaturas(cambios.map(\.foto))
        let nombre = informe.tarea.nombre
        pasoPropio { registrarSincronizacion(cambios, haciaAtras: true, nombre: nombre) }
    }
}

/// Las fotos que se miden, al pie de la ventana: cuántas lleva y cancelar.
struct BarraDeMedida: View {
    var m: Modelo

    var body: some View {
        if let t = m.medidaEnLote {
            HStack(spacing: 10) {
                ProgressView(value: Double(t.miradas), total: Double(max(t.total, 1))).frame(maxWidth: 240)
                Text("\(t.tarea.haciendo): \(t.miradas) de \(t.total)").font(.callout).monospacedDigit()
                Spacer()
                Button("Cancelar") { m.cancelarMedidaEnLote() }.help("No se cambia ninguna foto")
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(.bar)
        }
    }
}
