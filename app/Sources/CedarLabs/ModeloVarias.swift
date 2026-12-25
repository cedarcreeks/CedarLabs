import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Cambiar varias fotos a la vez, cada una desde lo suyo (T085, DT116): sumar a un ajuste e igualar la exposición, en Studio, y pegar
/// los ajustes de la foto que se veía antes.
extension Modelo {
    static let sumables: [ControlSumable] = (try? ControlSumable.todos()) ?? []

    /// La barra sólo sale donde se ven todas las que cambia.
    var seRetocanVarias: Bool { espacio == .studio && fotosElegidas.count > 1 }

    // MARK: Sumar

    /// Suma `cuanto` a un ajuste en cada elegida, en un paso de deshacer. Lo que no se pueda se cuenta en la barra, sin aviso delante:
    /// se pulsa muchas veces seguidas.
    func sumarEnLasElegidas(_ control: ControlSumable, _ cuanto: Double) {
        guard seRetocanVarias, medidaEnLote == nil, let b = biblioteca else { return }
        acabarPulsacion()
        var resumen = ResumenDeVarias(nombre: "\(control.nombre) \(ControlSumable.etiqueta(cuanto))")
        var informe = InformeSincronizacion(), cambios: [CambioSincronizado] = []
        for f in fotosElegidas {
            do {
                let antes = try documentoDe(f.id)
                guard case let .proceso2(d) = antes else {
                    resumen.fallos["su versión es de 0.1", default: []].append(f.nombre)
                    continue
                }
                let r = try d.sumando(control.id, cuanto)
                if r.tope { resumen.topes.append(f.nombre) }
                guard r.documento != d else { continue }
                cambios.append(try guardarEnVarias(f, antes, .proceso2(r.documento), &informe, en: b, paso: resumen.nombre))
                resumen.cambiadas += 1
            } catch { resumen.fallos[frase(error), default: []].append(f.nombre) }
        }
        resumenDeVarias = (elegidas, resumen)
        guard !cambios.isEmpty else { return }
        if let s = seleccion, informe.cambiadas.contains(s) { releerDocumento() }
        recargarBiblioteca()
        rehacerMiniaturas(informe.cambiadas)
        registrarSincronizacion(cambios, haciaAtras: true, nombre: resumen.nombre)
    }

    /// ⌥← y ⌥→, poco; con ⇧, mucho. Devuelve si era suya. Mantenida, cuenta una vez. En un campo de texto, ⌥→ es del campo: por eso no
    /// son atajos de los botones, que se la quitarían.
    func teclaVarias(_ e: NSEvent) -> Bool {
        guard seRetocanVarias, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil, e.keyCode == 123 || e.keyCode == 124 else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods == .option || mods == [.option, .shift] else { return false }
        let c = controlDeVarias, cuanto = mods.contains(.shift) ? c.grande : c.paso
        if !e.isARepeat { sumarEnLasElegidas(c, e.keyCode == 123 ? -cuanto : cuanto) }
        return true
    }

    // MARK: Igualar la exposición

    /// Por qué no se puede igualar a la foto activa, o `nil`.
    var motivoSinIgualar: String? {
        guard let r = revelado else { return "La foto activa está revelada con 0.1." }
        if r.material.hasPrefix("negative") { return "La foto activa es un negativo: sus datos son los de copiar la película, no los de la foto." }
        return nil
    }

    /// Pone en las demás elegidas la exposición que las iguala a la activa, según la velocidad, el diafragma y el ISO de cada una.
    func igualarExposicion() {
        guard seRetocanVarias, medidaEnLote == nil, motivoSinIgualar == nil, let r = revelado, let activa = fotoSeleccionada else { return }
        let demas = fotosElegidas.filter { $0.id != activa.id }, ruta = activa.path
        Task {
            let suya = await Task.detached(priority: .userInitiated) { Result { try DatosDeLaToma.leer(ruta: ruta) } }.value
            switch suya {
            case .success(let t):
                guard let luz = t.luz else {
                    aviso = "\(activa.nombre) no dice con qué velocidad, diafragma e ISO se hizo: no hay a qué igualar las demás. «Auto» mide cada foto."
                    return
                }
                medirEnLote(.igualar(a: r, luz: luz), demas)
            case .failure(let e): aviso = "No se pudieron leer los datos de \(activa.nombre): \(frase(e))"
            }
        }
    }

    // MARK: Pegar lo de la anterior

    /// La que se veía antes que ésta, si sigue en la biblioteca.
    var fotoAnterior: Foto? { fotos.first { $0.id == vistaAntes && $0.id != seleccion } }

    var tituloPegarAnterior: String {
        guard let a = fotoAnterior else { return "Pegar los de la foto anterior" }
        let n = fotosAMarcar.count(where: { $0.id != a.id })
        return "Pegar los de «\(a.nombre)»" + (n > 1 ? " en las \(n) elegidas" : "")
    }

    var puedePegarAnterior: Bool { hayFoto && medidaEnLote == nil && fotoAnterior != nil && fotosAMarcar.contains { $0.id != vistaAntes } }

    /// Sus ajustes, con los grupos que estén marcados para copiar: lo mismo que ir a ella, copiar, volver y pegar.
    func pegarDeLaAnterior() {
        guard puedePegarAnterior, let a = fotoAnterior else { return }
        do {
            let origen = try documentoDe(a.id)
            let grupos: [String]? = if case .proceso2 = origen { Modelo.grupos.map(\.id).filter(gruposElegidos.contains) } else { nil }
            let destinos = fotosAMarcar.filter { $0.id != a.id }, nombre = "Pegar de «\(a.nombre)»"
            // En la que se ve, como pegar: con el deshacer de la foto, que conserva sus pasos de antes.
            guard destinos.map(\.id) == [seleccion] else { return pegarEnVarias(origen, grupos, en: destinos, nombre: nombre, verbo: "pegó") }
            acabarPulsacion()
            let (d, sinConversion) = try conLoDe(origen, grupos, documento)
            confirmar(d, desde: documento, nombre: nombre)
            if sinConversion { aviso = "\(GrupoAjustes.delNegativo(grupos ?? [])) de «\(a.nombre)» no se pegó: sólo se pega entre fotos del mismo material. Lo demás, sí." }
        } catch { aviso = "No se pegó lo de «\(a.nombre)»: \(frase(error))." }
    }
}

/// Al pie de Studio, con varias elegidas: un ajuste y cuánto sumarle en cada una, e igualar la exposición.
struct BarraVarias: View {
    @Bindable var m: Modelo

    var body: some View {
        if m.seRetocanVarias, let c = Modelo.sumables.first(where: { $0.id == m.controlDeVarias.id }) {
            HStack(spacing: 10) {
                Text("\(m.fotosElegidas.count) elegidas").monospacedDigit().foregroundStyle(.secondary)
                Picker("Ajuste", selection: $m.controlDeVarias) { ForEach(Modelo.sumables) { Text($0.nombre).tag($0) } }
                    .labelsHidden().fixedSize()
                    .help("El ajuste que se suma en cada foto elegida, desde el valor que tenga.")
                HStack(spacing: 4) {
                    boton(-c.grande, "⌥⇧←")
                    boton(-c.paso, "⌥←")
                    boton(c.paso, "⌥→")
                    boton(c.grande, "⌥⇧→")
                }
                .disabled(m.medidaEnLote != nil)
                Button("Igualar la exposición") { m.igualarExposicion() }
                    .disabled(m.motivoSinIgualar != nil || m.medidaEnLote != nil)
                    .help(m.motivoSinIgualar ?? "Deja las demás con la luz de «\(m.fotoSeleccionada?.nombre ?? "")», según la velocidad, el diafragma y el ISO de cada una. Para la misma escena con otros ajustes; si cambió la luz, «Auto».")
                Spacer(minLength: 0)
                if let (de, r) = m.resumenDeVarias, de == m.elegidas {
                    Text(r.frase).lineLimit(1).truncationMode(.tail).foregroundStyle(.secondary)
                        .help(r.detalle ?? "«Edición ▸ Deshacer» las devuelve todas a la vez.")
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(.bar)
        }
    }

    private func boton(_ cuanto: Double, _ tecla: String) -> some View {
        Button(ControlSumable.etiqueta(cuanto)) { m.sumarEnLasElegidas(m.controlDeVarias, cuanto) }
            .monospacedDigit()
            .help("\(m.controlDeVarias.nombre) \(ControlSumable.etiqueta(cuanto)) en cada una (\(tecla))")
    }
}
