import CedarKit
import SwiftUI

/// Las proporciones de recorte propias (T099): se escriben en una hoja, con nombre se quedan en el menú, y se quitan desde él.
extension Modelo {
    static let claveProporciones = CommandLine.arguments.contains("--guion") ? "guion.proporcionesPropias" : "proporcionesPropias"
    static func proporcionesGuardadas() -> ProporcionesPropias {
        ProporcionesPropias(json: UserDefaults.standard.data(forKey: claveProporciones), deFabrica: proporciones)
    }

    func pedirProporcion() { hojaProporcion = BorradorProporcion(bloqueada: vistaRecorte?.proporcion) }

    /// «Aplicar»: con nombre, además se guarda. Si no se puede guardar tampoco se aplica, y la hoja dice por qué.
    func aplicarHojaProporcion() {
        guard let h = hojaProporcion else { return }
        guard let (x, y) = h.medida else {
            hojaProporcion?.error = ProporcionesPropias.noVale.description
            return
        }
        if !h.nombre.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            do { try proporcionesPropias.guardar(h.nombre, x, y, deFabrica: Self.proporciones) } catch {
                hojaProporcion?.error = "\(error)"
                return
            }
        }
        hojaProporcion = nil
        ordenRecorte("crop.aspect", ["aspect": [x, y]], nombre: "Proporción")
    }
}

/// El final del menú de proporciones: las propias, «Otra proporción…» y cómo quitar una.
struct ProporcionesTuyas: View {
    var m: Modelo

    var body: some View {
        let mias = m.proporcionesPropias.todas
        Section("Tuyas") {
            ForEach(mias) { p in
                Button(p.nombre) { m.ordenRecorte("crop.aspect", ["aspect": [p.ancho, p.alto]], nombre: "Proporción") }
            }
            Button("Otra proporción…") { m.pedirProporcion() }
            if !mias.isEmpty {
                Menu("Quitar del menú") {
                    ForEach(mias) { p in Button(p.nombre) { m.proporcionesPropias.quitar(p.nombre) } }
                }
            }
        }
    }
}

struct HojaProporcion: View {
    @Bindable var m: Modelo

    private func campo(_ k: WritableKeyPath<BorradorProporcion, String>) -> Binding<String> {
        Binding(get: { m.hojaProporcion?[keyPath: k] ?? "" }, set: { m.hojaProporcion?[keyPath: k] = $0 })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Otra proporción").font(.headline)
            HStack {
                TextField("Ancho", text: campo(\.ancho)).frame(width: 90)
                Text("×")
                TextField("Alto", text: campo(\.alto)).frame(width: 90)
            }
            Text("Ancho y alto, tal cual: 9\u{a0}×\u{a0}16 es vertical y 16\u{a0}×\u{a0}9, apaisada.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            TextField("Nombre", text: campo(\.nombre), prompt: Text("Con un nombre, se queda en el menú"))
            if let e = m.hojaProporcion?.error {
                Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancelar") { m.hojaProporcion = nil }.keyboardShortcut(.cancelAction)
                Button("Aplicar") { m.aplicarHojaProporcion() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 320)
    }
}
