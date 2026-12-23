import AppKit
import CedarKit
import SwiftUI

/// El técnico de laboratorio (0.6, DT086): cada negativo color que se abre se juzga solo, y si se puede mejorar se propone la
/// copia que haría un laboratorio, con su aspecto al lado. No se aplica hasta que se acepta, y es un paso de deshacer. Juzgar y
/// corregir lo hace el motor (`tecnico.rs`).
struct JuicioDeFoto {
    /// Lo juzgado: si el documento ya es otro, el juicio es viejo.
    let documento: DocumentoRevelado
    let juicio: Result<JuicioNegativo, CedarError>
    /// La copia propuesta y cómo se ve.
    let propuesta: DocumentoRevelado?
    let vista: CGImage?
}

extension Modelo {
    /// Lo que hay que juzgar: la foto y su documento, si es un negativo color y no se está midiendo.
    var paraJuzgar: DocumentoRevelado? {
        guard let r = revelado, r.material == "negative_colour", !midiendo else { return nil }
        return r
    }

    /// Juzga el documento de ahora. Espera a que deje de cambiar (un arrastre son decenas de documentos por segundo): quien la
    /// llama la cancela con cada cambio.
    func juzgar() async {
        guard let r = paraJuzgar, let s = revelador?.sesion, let id = seleccion else {
            tecnico = nil
            return
        }
        if tecnico?.documento == r { return }
        try? await Task.sleep(for: .milliseconds(350))
        if Task.isCancelled { return }
        let j = await Task.detached(priority: .utility) { () -> JuicioDeFoto in
            do {
                let juicio = try s.juzgarNegativo(r)
                guard juicio.propone else { return JuicioDeFoto(documento: r, juicio: .success(juicio), propuesta: nil, vista: nil) }
                let copia = try s.copiaDeLaboratorio(r)
                return JuicioDeFoto(documento: r, juicio: .success(juicio), propuesta: copia, vista: try s.revelar(copia, ladoMayor: 320))
            } catch {
                let e = error as? CedarError ?? CedarError(codigo: 0, mensaje: "\(error)")
                return JuicioDeFoto(documento: r, juicio: .failure(e), propuesta: nil, vista: nil)
            }
        }.value
        guard !Task.isCancelled, seleccion == id, revelado == r else { return }
        tecnico = j
    }

    /// Acepta la propuesta: un paso de deshacer.
    func corregirComoLaboratorio() {
        guard let t = tecnico, let copia = t.propuesta, t.documento == revelado else { return }
        confirmar(.proceso2(copia), desde: documento, nombre: "Corregir como un laboratorio")
    }
}

private extension CedarError {
    /// Por qué no se puede juzgar, sin el tipo de error del motor delante: eso no le dice nada a quien mira la foto.
    var motivo: String {
        let tipo = "documento de edición no válido: "
        let m = mensaje.hasPrefix(tipo) ? String(mensaje.dropFirst(tipo.count)) : mensaje
        return m.prefix(1).uppercased() + m.dropFirst()
    }
}

/// El técnico en varias fotos: cuántas lleva miradas.
struct TecnicoEnLote {
    var miradas = 0
    let total: Int
    let tarea: Task<Void, Never>
}

/// Lo que hizo en cada una, por nombre.
struct InformeTecnico: Equatable {
    var corregidas: [String] = []
    var bien: [String] = []
    var otroMaterial: [String] = []
    /// Las que seguían la interpretación de su carrete y ahora tienen la suya.
    var excepciones: [String] = []
    /// Cambiaron mientras se miraban: no se pisan.
    var cambiadas: [String] = []
    /// Por qué no se pudieron juzgar, con las fotos de cada motivo.
    var fallos: [String: [String]] = [:]

    var texto: String {
        func lista(_ n: [String]) -> String { n.count > 5 ? n.prefix(4).joined(separator: ", ") + " y \(n.count - 4) más" : n.joined(separator: ", ") }
        var l = [corregidas.isEmpty ? "No se corrigió ninguna." : "Corregidas: \(corregidas.count). «Edición ▸ Deshacer» las devuelve todas a la vez."]
        if !bien.isEmpty { l.append("Ya salían bien: \(lista(bien)).") }
        if !otroMaterial.isEmpty { l.append("No son negativos color: \(lista(otroMaterial)).") }
        for (motivo, fotos) in fallos.sorted(by: { $0.key < $1.key }) { l.append("\(motivo): \(lista(fotos)).") }
        if !cambiadas.isEmpty { l.append("Cambiaron mientras tanto y no se tocaron: \(lista(cambiadas)).") }
        if !excepciones.isEmpty { l.append("Seguían la interpretación de su carrete y ahora tienen la suya: \(lista(excepciones)).") }
        return l.joined(separator: "\n\n")
    }
}

/// Varias a la vez: se juzga cada una como si estuviera abierta y se corrigen las que lo piden, en un solo paso de deshacer.
extension Modelo {
    var tituloCorregirElegidas: String {
        fotosElegidas.count > 1 ? "Corregir las \(fotosElegidas.count) elegidas como un laboratorio" : "Corregir como un laboratorio"
    }

    var puedeCorregirElegidas: Bool {
        guard tecnicoEnLote == nil else { return false }
        return fotosElegidas.count > 1 || tecnico.map { $0.propuesta != nil && $0.documento == revelado } ?? false
    }

    func corregirElegidasComoLaboratorio() {
        guard puedeCorregirElegidas else { return }
        let elegidas = fotosElegidas
        guard elegidas.count > 1 else { return corregirComoLaboratorio() }
        tecnicoEnLote = TecnicoEnLote(total: elegidas.count, tarea: Task { await corregirEnLote(elegidas) })
    }

    /// Lo deja como estaba: hasta el final no se guarda nada.
    func cancelarTecnicoEnLote() { tecnicoEnLote?.tarea.cancel() }

    private func corregirEnLote(_ elegidas: [Foto]) async {
        defer { tecnicoEnLote = nil }
        var informe = InformeTecnico(), copias: [(foto: Foto, antes: Documento, despues: Documento)] = []
        for f in elegidas {
            if case let .proceso2(r)? = try? documentoDe(f.id), r.material == "negative_colour" {
                let ruta = f.path
                let copia = await Task.detached(priority: .userInitiated) { () -> Result<DocumentoRevelado?, CedarError> in
                    do {
                        let s = try SesionMotor(ruta: ruta)
                        return .success(try s.juzgarNegativo(r).propone ? try s.copiaDeLaboratorio(r) : nil)
                    } catch { return .failure(error as? CedarError ?? CedarError(codigo: 0, mensaje: "\(error)")) }
                }.value
                switch copia {
                case .success(let c?): copias.append((f, .proceso2(r), .proceso2(c)))
                case .success(nil): informe.bien.append(f.nombre)
                case .failure(let e): informe.fallos[e.motivo, default: []].append(f.nombre)
                }
            } else { informe.otroMaterial.append(f.nombre) }
            if Task.isCancelled { return }
            tecnicoEnLote?.miradas += 1
        }
        aplicarCopias(copias, &informe)
        ultimoTecnicoEnLote = informe
        aviso = informe.texto
    }

    private func aplicarCopias(_ copias: [(foto: Foto, antes: Documento, despues: Documento)], _ informe: inout InformeTecnico) {
        guard let b = biblioteca else { return }
        var cambios: [CambioSincronizado] = []
        for c in copias {
            do {
                guard try documentoDe(c.foto.id) == c.antes else {
                    informe.cambiadas.append(c.foto.nombre)
                    continue
                }
                // Una que sigue a su carrete no admite una interpretación distinta (DT023): pasa a tener la suya, y se dice.
                let version = try b.versiones(foto: c.foto.id).first(where: \.current)
                if let v = version, v.follows_roll {
                    try b.seguirCarrete(version: v.id, false)
                    informe.excepciones.append(c.foto.nombre)
                }
                try b.guardar(c.despues, foto: c.foto.id)
                cambios.append(CambioSincronizado(foto: c.foto.id, version: version?.id, antes: c.antes, despues: c.despues))
                informe.corregidas.append(c.foto.nombre)
            } catch { informe.fallos["\(error)", default: []].append(c.foto.nombre) }
        }
        guard !cambios.isEmpty else { return }
        recargarBiblioteca()
        if cambios.contains(where: { $0.foto == seleccion }) {
            releerVersiones()
            releerDocumento()
        }
        rehacerMiniaturas(cambios.map(\.foto))
        pasoPropio { registrarSincronizacion(cambios, haciaAtras: true, nombre: "Corregir como un laboratorio") }
    }
}

/// Las fotos que mira el técnico, al pie de la ventana: cuántas lleva y cancelar.
struct BarraTecnico: View {
    var m: Modelo

    var body: some View {
        if let t = m.tecnicoEnLote {
            HStack(spacing: 10) {
                ProgressView(value: Double(t.miradas), total: Double(max(t.total, 1))).frame(maxWidth: 240)
                Text("Mirando los negativos: \(t.miradas) de \(t.total)").font(.callout).monospacedDigit()
                Spacer()
                Button("Cancelar") { m.cancelarTecnicoEnLote() }.help("No se cambia ninguna foto")
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(.bar)
        }
    }
}

/// Qué se juzga: dos fotos pueden tener el mismo documento.
private struct Encargo: Equatable {
    let foto: Foto.ID?
    let documento: DocumentoRevelado?
}

/// El juicio en el inspector, debajo del material.
struct TecnicoDeLaboratorio: View {
    var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let t = m.tecnico {
                switch t.juicio {
                case .success(let j):
                    if j.hallazgos.isEmpty {
                        Label("El negativo sale bien como está", systemImage: "checkmark.circle").foregroundStyle(.green)
                    }
                    // La propuesta, antes que sus motivos: con ellos delante, el botón quedaba fuera de la vista.
                    if let v = t.vista {
                        PropuestaDelTecnico(ahora: m.seleccion.flatMap { m.miniaturas[$0] }, propuesta: v)
                        Button("Corregir como un laboratorio") { m.corregirComoLaboratorio() }
                            .disabled(t.documento != m.revelado)
                            .help("Cambia la medida del negativo por la copia que haría un laboratorio y pone a cero sus controles. Se deshace con ⌘Z.")
                        if j.preset {
                            Text("Con el preset «Noritsu», que puedes cambiar después.").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    if m.fotosElegidas.count > 1 {
                        Button("Corregir las \(m.fotosElegidas.count) elegidas") { m.corregirElegidasComoLaboratorio() }
                            .disabled(!m.puedeCorregirElegidas)
                            .help("Mira cada negativo color de los elegidos y corrige los que lo piden, en un solo paso de deshacer.")
                    }
                    ForEach(j.hallazgos) { h in HallazgoDelTecnico(h: h) }
                case .failure(let e):
                    Label(e.motivo, systemImage: "questionmark.circle").font(.callout).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: Encargo(foto: m.seleccion, documento: m.paraJuzgar)) { await m.juzgar() }
    }
}

struct HallazgoDelTecnico: View {
    let h: JuicioNegativo.Hallazgo

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: h.arregla ? "wand.and.stars" : "info.circle")
                .foregroundStyle(h.arregla ? Color.orange : Color.secondary)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: 2) {
                Text(h.titulo).fontWeight(.medium)
                Text(h.detalle).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
        .help(h.arregla ? "La corrección lo arregla." : "Está en la película: ninguna corrección lo cambia.")
    }
}

/// La foto de ahora y la propuesta, una al lado de la otra.
struct PropuestaDelTecnico: View {
    let ahora: CGImage?
    let propuesta: CGImage

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            if let a = ahora { copia(a, "Ahora") }
            copia(propuesta, "Propuesta")
        }
    }

    private func copia(_ i: CGImage, _ pie: String) -> some View {
        VStack(spacing: 3) {
            Image(decorative: i, scale: 1).resizable().interpolation(.high).scaledToFit()
                .frame(maxWidth: .infinity, maxHeight: 170)
            Text(pie).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(pie == "Ahora" ? "La foto como sale ahora" : "La foto con la corrección propuesta")
    }
}
