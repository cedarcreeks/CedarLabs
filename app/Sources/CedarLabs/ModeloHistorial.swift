import CedarKit
import SwiftUI

/// El historial de la foto activa (T084, DT120): lo guarda la biblioteca con cada paso; aquí, leerlo y volver a uno.
extension Modelo {
    /// Se lee sólo con la lista a la vista: guardar no espera por algo que no se ve.
    func releerHistorial() {
        guard historialDesplegado, let v = versionActual, let b = biblioteca else { return historial = [] }
        historial = (try? b.historial(version: v.id)) ?? []
    }

    /// Los pasos de ahora, aunque la lista esté plegada (los menús).
    private var pasosDeAhora: [PasoHistorial] {
        guard let v = versionActual, let b = biblioteca else { return [] }
        return (try? b.historial(version: v.id)) ?? []
    }

    func irAlPaso(_ p: PasoHistorial) {
        guard !p.current, let v = versionActual, let b = biblioteca else { return }
        dejarLaPulsacion()
        do {
            confirmar(try b.documentoDelPaso(version: v.id, p.seq), desde: documento, nombre: "Volver a «\(p.name)»")
        } catch { aviso = "No se pudo volver a ese paso: \(frase(error))" }
    }

    /// Uno antes o uno después del que está puesto. A diferencia de deshacer, sigue ahí tras cerrar la app.
    func pasoVecino(_ n: Int) {
        guard let p = Historial.vecino(pasosDeAhora, n) else { return }
        irAlPaso(p)
    }
}

/// La lista, del más nuevo al más viejo: un clic vuelve a ese paso.
struct HistorialFoto: View {
    @Bindable var m: Modelo

    var body: some View {
        DisclosureGroup(isExpanded: $m.historialDesplegado) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    let filas = Historial.filas(m.historial), puesta = filas.first(where: \.puesta)?.id ?? .max
                    ForEach(filas.reversed()) { f in
                        Button { m.irAlPaso(f.ultimo) } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "checkmark").font(.caption.bold()).opacity(f.puesta ? 1 : 0)
                                Text(f.titulo).lineLimit(1).truncationMode(.middle)
                                Spacer(minLength: 8)
                                Text(f.ultimo.cuando()).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                            }
                            .foregroundStyle(f.id > puesta ? .secondary : .primary)
                            .padding(.vertical, 3)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(f.puesta ? "\(f.titulo), el que está puesto" : f.titulo)
                        .help(f.ultimo.current ? "Así está la foto ahora" : f.veces > 1 ? "Volver al último de estos \(f.veces) toques; de uno en uno, en Foto ▸ Historial" : "Volver a este paso (se puede deshacer)")
                    }
                }
            }
            .frame(maxHeight: 200)
        } label: {
            let n = Historial.filas(m.historial).count
            Text(n > 1 ? "Historial · \(n) pasos" : "Historial")
        }
    }
}
