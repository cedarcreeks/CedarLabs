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
                    Label(frase(e), systemImage: "questionmark.circle").font(.callout).foregroundStyle(.secondary)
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
