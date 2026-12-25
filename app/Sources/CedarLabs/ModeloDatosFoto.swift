import CedarDesignSystem
import CedarKit
import SwiftUI

/// «Foto ▸ Datos de la foto…» (T018): título, cuándo y con qué se hizo, y de quién es, escritos a mano. Son de la foto y no de una
/// versión, valen para todas las elegidas a la vez y salen en lo que se exporta.
extension Modelo {
    struct EdicionDatos {
        var borrador: BorradorDatos
        /// Lo que saldrá del fichero, si es una sola y está abierta.
        var fichero: FichaToma?
    }

    var tituloDatosFoto: String { fotosAMarcar.count > 1 ? "Datos de las \(fotosAMarcar.count) elegidas…" : "Datos de la foto…" }

    func pedirDatosFoto() {
        let suyas = fotosAMarcar
        guard !suyas.isEmpty, !hojaDelante else { return }
        edicionDatos = EdicionDatos(borrador: BorradorDatos(suyas))
        ponerPistas()
    }

    /// Lo que dirá el fichero en lo que se deje vacío, con la cámara que haya escrita.
    private func ponerPistas() {
        guard let b = edicionDatos?.borrador, b.fotos.count == 1, let s = seleccion, b.fotos[s] != nil else { return }
        edicionDatos?.fichero = try? revelador?.sesion.toma(b.soloLaCamara)
    }

    func escribirDato(_ c: DatosFoto.Campo, _ texto: String) {
        guard let antes = edicionDatos?.borrador[c], antes != texto else { return }
        edicionDatos?.borrador[c] = texto
        if c == .camara { ponerPistas() }
    }

    /// Lo guarda en las que cambian, en un paso de deshacer. Si algo no vale, la hoja sigue abierta y lo dice.
    func guardarDatosFoto() {
        guard let e = edicionDatos else { return }
        do {
            let cambios = try e.borrador.cambios()
            if !cambios.isEmpty {
                try ponerDatos(cambios.map { ($0.foto, $0.despues) })
                registrarDatos(volver: cambios.map { ($0.foto, $0.antes) }, repetir: cambios.map { ($0.foto, $0.despues) })
            }
            edicionDatos = nil
        } catch {
            edicionDatos?.borrador.error = (error as? CedarError)?.mensaje ?? "\(error)"
        }
    }

    private func ponerDatos(_ datos: [(Foto.ID, DatosFoto)]) throws {
        guard let b = biblioteca else { return }
        let nuevas = Dictionary(uniqueKeysWithValues: try b.escribir(datos.map { (foto: $0.0, datos: $0.1) }).map { ($0.id, $0) })
        fotos = fotos.map { nuevas[$0.id] ?? $0 }
        if let s = seleccion, let f = nuevas[s] { releerToma(f) }
    }

    /// Con el destino de la biblioteca, como las marcas: los pasos del modelo se vacían al cambiar de foto (DT008).
    private func registrarDatos(volver: [(Foto.ID, DatosFoto)], repetir: [(Foto.ID, DatosFoto)]) {
        undoManager?.registerUndo(withTarget: deshacerBiblioteca) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                do { try self.ponerDatos(volver) } catch {
                    self.aviso = "No se pudieron cambiar los datos: \(error)"
                    return
                }
                self.registrarDatos(volver: repetir, repetir: volver)
            }
        }
        undoManager?.setActionName("Datos de la foto")
    }
}

struct EscribeDatos: ViewModifier {
    @Bindable var m: Modelo

    func body(content: Content) -> some View {
        content.sheet(isPresented: Binding(get: { m.edicionDatos != nil }, set: { if !$0 { m.edicionDatos = nil } })) { HojaDatosFoto(m: m) }
    }
}

struct HojaDatosFoto: View {
    @Bindable var m: Modelo

    private func campo(_ c: DatosFoto.Campo) -> Binding<String> {
        Binding(get: { m.edicionDatos?.borrador[c] ?? "" }, set: { m.escribirDato(c, $0) })
    }

    var body: some View {
        let b = m.edicionDatos?.borrador, n = b?.fotos.count ?? 0
        VStack(alignment: .leading, spacing: 12) {
            Text(n > 1 ? "Datos de \(n) fotos" : "Datos de la foto").font(.headline)
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 8) {
                ForEach(DatosFoto.Campo.allCases, id: \.self) { c in
                    GridRow {
                        Text(c.nombre).foregroundStyle(.secondary).gridColumnAlignment(.trailing)
                        VStack(alignment: .leading, spacing: 3) {
                            TextField(c.nombre, text: campo(c), prompt: Text(b?.pista(c, fichero: m.edicionDatos?.fichero) ?? ""), axis: c == .pie ? .vertical : .horizontal)
                                .labelsHidden()
                                .lineLimit(c == .pie ? 2...5 : 1...1)
                            if c == .fecha, let f = b?.fechaEntendida, !f.dicha.isEmpty {
                                Text(f.dicha).font(.caption).foregroundStyle(f.vale ? AnyShapeStyle(.secondary) : AnyShapeStyle(Tema.cedro))
                            }
                        }
                    }
                }
            }
            Text(n > 1 ? "Sólo cambia lo que escribas, y en todas. Lo que dejes vacío será lo que diga cada fichero."
                 : "Lo que dejes vacío será lo que diga el fichero.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Text("Salen en lo que exportes; el original no se toca. Con otra cámara que la del fichero, su velocidad, su diafragma y su ISO no salen: son los de copiar la película.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if let e = b?.error {
                Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout).fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancelar") { m.edicionDatos = nil }.keyboardShortcut(.cancelAction)
                Button("Guardar") { m.guardarDatosFoto() }.keyboardShortcut(.defaultAction)
            }
        }
        .textFieldStyle(.roundedBorder)
        .padding(20)
        .frame(width: 440)
    }
}
