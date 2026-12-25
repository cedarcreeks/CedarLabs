import CedarKit
import SwiftUI

/// Los ajustes de una máscara, guardados para otras (T071, DT141). Son de la biblioteca y no de una foto: ponerlos es un paso de
/// deshacer; guardarlos, renombrarlos o quitarlos no cambia ninguna foto.
extension Modelo {
    /// Al abrir la biblioteca y cuando cambian. Si no se leen, lo demás sigue.
    func recargarAjustesGuardados() {
        do { ajustesGuardados = try biblioteca?.ajustesMascara() ?? [] } catch {
            ajustesGuardados = []
            aviso = "No se pudieron leer los ajustes de máscara guardados: \(error)"
        }
        ajustesPuestosAlDia()
    }

    /// Los de la máscara elegida, como se guardan.
    var ajustesDeLaElegida: [String: Double] { mascaraElegida.map { Mascara.paraGuardar(valoresDeMascara($0)) } ?? [:] }

    /// Pone unos guardados en la elegida; lo que no llevan queda a cero, y la forma no cambia.
    func ponerAjustesGuardados(_ g: AjustesMascara) {
        guard let x = mascara else { return }
        ordenMascara("mask.applyEffect", ["id": x.id, "values": g.ajustes], nombre: "Ajustes «\(g.nombre)»")
    }

    func moverMascara(_ x: Mascara, _ cuanto: Int) {
        ordenMascara("mask.move", ["id": x.id, "delta": cuanto], nombre: cuanto < 0 ? "Subir la máscara" : "Bajar la máscara")
    }

    /// Lo que pide la hoja de las máscaras. Un error (un nombre vacío o repetido) se queda en ella.
    func aceptarHojaMascara() {
        guard var h = hojaMascara else { return }
        let nombre = h.texto.trimmingCharacters(in: .whitespacesAndNewlines)
        if h.modo == .renombrar { return guardarNombreMascara() }
        guard let b = biblioteca else { return }
        do {
            switch h.modo {
            case .renombrar: break
            case .guardarAjustes: _ = try b.crearAjustesMascara(nombre, ajustesDeLaElegida)
            case .renombrarAjustes: _ = try b.renombrarAjustesMascara(h.id, a: nombre)
            case .cambiarAjustes: _ = try b.cambiarAjustesMascara(h.id, ajustesDeLaElegida)
            case .quitarAjustes: try b.borrarAjustesMascara(h.id)
            case .quitarCarpeta: try b.borrarCarpetaAjustesMascara(h.texto)
            }
            hojaMascara = nil
            recargarAjustesGuardados()
        } catch {
            h.error = frase(error)
            hojaMascara = h
        }
    }
}

/// El menú de los guardados, encima de los deslizadores de la elegida. Su rótulo dice cuáles lleva puestos, si son unos.
struct MenuAjustesGuardados: View {
    var m: Modelo

    var body: some View {
        let puestos = m.ajustesPuestos
        Menu(m.ajustesGuardados.first { $0.id == puestos }.map { "Ajustes: \($0.nombre)" } ?? "Ajustes guardados") {
            porCarpetas { g in
                Toggle(g.nombre, isOn: Binding(get: { g.id == puestos }, set: { _ in m.ponerAjustesGuardados(g) }))
            }
            if !m.ajustesGuardados.isEmpty { Divider() }
            Button("Guardar los de esta máscara…") { m.hojaMascara = BorradorMascara(id: 0, texto: "", modo: .guardarAjustes) }
                .disabled(!m.mascaraConAjustes)
            if !m.ajustesGuardados.isEmpty {
                Menu("Cambiarlos por los de esta máscara") {
                    porCarpetas { g in hoja(g, .cambiarAjustes).disabled(g.id == puestos) }
                }
                .disabled(!m.mascaraConAjustes)
                Menu("Renombrar") { porCarpetas { g in hoja(g, .renombrarAjustes) } }
                Menu("Eliminar") { porCarpetas(entera: true) { g in hoja(g, .quitarAjustes) } }
            }
            Divider()
            Button("Importar de Lightroom…") { m.dialogoImportarPresets() }
        }
        .fixedSize()
        .frame(maxWidth: .infinity, alignment: .leading)
        .help("Los ajustes de una máscara, guardados para ponerlos en otra. La forma no va con ellos.")
    }

    /// Los guardados: los sueltos y, debajo, un menú por carpeta. `entera`, si la carpeta se puede eliminar con todo.
    private func porCarpetas(entera: Bool = false, @ViewBuilder _ fila: @escaping (AjustesMascara) -> some View) -> some View {
        ForEach(AjustesMascara.porCarpetas(m.ajustesGuardados), id: \.carpeta) { c in
            if let carpeta = c.carpeta {
                Menu(carpeta) {
                    ForEach(c.dentro) { fila($0) }
                    if entera {
                        Divider()
                        Button("La carpeta entera…") { m.hojaMascara = BorradorMascara(id: Int64(c.dentro.count), texto: carpeta, modo: .quitarCarpeta) }
                    }
                }
            } else {
                ForEach(c.dentro) { fila($0) }
            }
        }
    }

    private func hoja(_ g: AjustesMascara, _ modo: BorradorMascara.Modo) -> some View {
        Button("\(g.nombre)…") { m.hojaMascara = BorradorMascara(id: g.id, texto: g.nombre, modo: modo) }
    }
}
