import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Color por punto y la mezcla de color desde la foto (T081, DT114). Medir el color y lo que hace cada orden es del motor; aquí, qué
/// color está elegido, un paso de deshacer por gesto y cuándo se ve hasta dónde llega.
extension Modelo {
    static let seccionPuntos = "puntos", seccionMezcla = "mezcla", seccionMezclaBn = "bn", idMezclaEnFoto = "mezcla.foto"
    /// Lo que se mueve un deslizador por cada punto de pantalla que se arrastra: como en Lightcraft.
    static let pasoMezclaEnFoto = 0.5

    var puntosALaVista: Bool { esRevelado && desplegadas.contains(Self.seccionPuntos) }

    /// El color cogido con el que se trabaja: siempre hay uno si hay alguno.
    var colorElegido: Int? { vistaPuntos.flatMap { $0.puntos.isEmpty ? nil : min(max(puntoColor, 0), $0.puntos.count - 1) } }

    /// Lo que se dibuja, cada vez que cambia el documento, el elegido o la sección.
    func ponerVistaPuntos() {
        let v = puntosALaVista ? try? revelado?.vistaPuntosColor() : nil
        if v != vistaPuntos { vistaPuntos = v }
        let c = colorElegido.flatMap { v?.puntos[$0].controles } ?? []
        if c != controlesPunto { controlesPunto = c }
        // De color a blanco y negro, o al revés, ya no es la misma mezcla.
        if case .color(let que) = ajusteEnFoto, !arrastresOfrecidos.contains(que) { ajusteEnFoto = nil }
    }

    /// Al abrir o cerrar una sección.
    func coloresAbiertosOCerrados() {
        if !puntosALaVista, cuentagotas == .color { cuentagotas = nil }
        if case .color = ajusteEnFoto, !desplegadas.contains(aspecto?.bn == true ? Self.seccionMezclaBn : Self.seccionMezcla) { ajusteEnFoto = nil }
        ponerVistaPuntos()
    }

    // MARK: Los colores cogidos

    /// Por qué no se puede coger otro, si no se puede.
    var motivoSinCoger: String? {
        guard let v = vistaPuntos else { return "Sin foto." }
        if let motivo = v.motivo { return Self.conMayuscula(motivo) + "." }
        return v.puntos.count >= v.maximo ? "Caben \(v.maximo): quita uno para coger otro." : nil
    }

    static func conMayuscula(_ s: String) -> String { s.prefix(1).uppercased() + s.dropFirst() }

    /// Elegir otro color: si había un deslizador elegido, el mismo del nuevo.
    func elegirColor(_ i: Int) {
        guard let v = vistaPuntos, v.puntos.indices.contains(i), i != colorElegido else { return }
        let campo = controlElegido.flatMap { ControlInspector.esDePunto($0) ? $0.split(separator: ".").last.map(String.init) : nil }
        acabarPulsacion()
        puntoColor = i
        if let campo { elegirControl("pointColor.\(i).\(campo)") }
    }

    /// El clic del cuentagotas: el color de ahí queda cogido y elegido, con las flechas en su tono. La foto todavía no cambia.
    func cogerColor(x: Double, y: Double) {
        guard let r = revelado, let s = sesionMotor, let id = seleccion else { return }
        acabarPulsacion()
        let anterior = documento
        Task {
            do {
                let c = try await Task.detached(priority: .userInitiated) { try s.color(en: r, x: x, y: y) }.value
                guard seleccion == id, documento == anterior, cuentagotas == .color else { return }
                let d = try r.cogiendo(c), n = vistaPuntos?.puntos.count ?? 0
                cuentagotas = nil
                puntoColor = n
                confirmar(.proceso2(d), desde: anterior, nombre: "Coger un color")
                if colorElegido == n { elegirControl("pointColor.\(n).hueShift") }
            } catch {
                guard seleccion == id, cuentagotas == .color else { return }
                notaCuentagotas = Self.conMayuscula(frase(error))
            }
        }
    }

    func quitarColor() {
        acabarPulsacion()
        guard let r = revelado, let i = colorElegido else { return }
        elegirControl(nil)
        do { confirmar(.proceso2(try r.sinColor(i)), desde: documento, nombre: "Quitar un color") } catch { aviso = "Color por punto: \(frase(error))" }
    }

    // MARK: Hasta dónde llega

    /// El color cogido cuyo alcance se ve en vez de la foto. Mientras se cambia el color no: se está mirando su efecto.
    var alcanceVisto: Int? {
        guard verAlcance, puntosALaVista, mostrarInspector, vistaPuntos?.motivo == nil, !arrastrandoControl, !herramientaRecorte, !herramientaRetocar,
              !herramientaLineas, cuentagotas == nil, ajusteEnFoto == nil, dibujandoMascara == nil, !mostrandoAntes else { return nil }
        return colorElegido
    }

    /// Lo que se ve en vez de la foto tal cual.
    var loDeEncima: Revelador.LoDeEncima? {
        controlMirado.map { .control($0) } ?? (motasEnNegativo ? .motas(Int(sensibilidadVistaMotas.rounded())) : nil)
            ?? alcanceVisto.map { .alcance($0) } ?? mascaraEnRojo.map { .mascara($0, colorMascara) }
    }

    // MARK: La mezcla, desde la foto

    /// Lo que se puede arrastrar: en blanco y negro, sólo lo clara que sale cada banda.
    var arrastresOfrecidos: [ArrastreColor] {
        guard let r = revelado, r.material != "negative_bw" else { return [] }
        return aspecto?.bn == true ? [.luminancia] : ArrastreColor.allCases
    }

    /// Los deslizadores que se están moviendo desde la foto, y por dónde van.
    var letreroMezcla: String? {
        guard !bandasEnFoto.isEmpty else { return nil }
        let nombres = Dictionary(secciones.flatMap(\.controles).map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        return bandasEnFoto.compactMap { id in nombres[id].map { "\($0.nombre) \($0.texto(enseñado($0)))" } }.joined(separator: " · ")
    }

    func llevarColor(_ que: ArrastreColor, _ c: ColorMedido, _ g: GestoEnFoto) {
        do {
            let d = Documento.proceso2(try g.base.arrastrando(que, c, g.subido * Self.pasoMezclaEnFoto))
            if d != documento { previsualizar(d, gesto: Self.idMezclaEnFoto) }
        } catch { aviso = "Mezcla de color: \(frase(error))" }
    }
}

// MARK: Vistas

/// Los colores cogidos, el cuentagotas y los deslizadores del elegido.
struct EditorColorPunto: View {
    @Bindable var m: Modelo

    var body: some View {
        let motivo = m.motivoSinCoger
        MuestrasDeColor(m: m)
        HStack {
            Toggle(isOn: Binding(get: { m.cuentagotas == .color }, set: { m.cuentagotas = $0 ? .color : nil })) { Label("Coger un color", systemImage: "eyedropper") }
                .toggleStyle(.button)
                .disabled(motivo != nil && m.cuentagotas != .color)
                .help(motivo ?? "Pulsa en la foto sobre el color que quieras cambiar.")
            Spacer()
            Button { m.quitarColor() } label: { Label("Quitar el color", systemImage: "trash").labelStyle(.iconOnly) }
                .disabled(m.colorElegido == nil)
                .help("Quita el color elegido. Con uno de sus deslizadores elegido, también Supr.")
        }
        if let v = m.vistaPuntos, let motivo = v.motivo, !v.puntos.isEmpty {
            Text(Modelo.conMayuscula(motivo) + ".").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        if !m.controlesPunto.isEmpty {
            Toggle("Ver qué alcanza", isOn: $m.verAlcance)
                .disabled(m.vistaPuntos?.motivo != nil)
                .help("Deja en su color lo que se va a mover, y lo demás en gris. Mientras cambias el color se ve la foto.")
            DeslizadoresDeColor(m: m)
        }
    }
}

/// Aparte de las muestras: moverlos cambia la muestra, y no hay que volver a hacerlos.
private struct DeslizadoresDeColor: View {
    @Bindable var m: Modelo

    var body: some View {
        ForEach(m.controlesPunto.filter(\.esencial)) { DeslizadorRevelado(m: m, c: $0) }
        DisclosureGroup("Más", isExpanded: Binding(
            get: { m.masDesplegadas.contains(Modelo.seccionPuntos) },
            set: { if $0 { m.masDesplegadas.insert(Modelo.seccionPuntos) } else { m.masDesplegadas.remove(Modelo.seccionPuntos) } })) {
            ForEach(m.controlesPunto.filter { !$0.esencial }) { DeslizadorRevelado(m: m, c: $0) }
        }
    }
}

private struct MuestrasDeColor: View {
    var m: Modelo

    var body: some View {
        if let v = m.vistaPuntos, !v.puntos.isEmpty {
            HStack(spacing: 5) {
                ForEach(v.puntos.indices, id: \.self) { i in
                    let elegido = i == m.colorElegido
                    Button { m.elegirColor(i) } label: { MuestraDeColor(punto: v.puntos[i], elegido: elegido) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Color \(i + 1) de \(v.puntos.count)")
                        .accessibilityAddTraits(elegido ? .isSelected : [])
                        .help(v.puntos[i].neutro ? "El color cogido, todavía sin cambiar." : "Arriba, el color cogido; abajo, en qué se convierte.")
                }
            }
        } else {
            Text("Coge un color de la foto y cámbialo sin tocar los demás.").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// El color cogido, en la mitad de arriba, y en qué se convierte, en la de abajo.
private struct MuestraDeColor: View {
    let punto: VistaPuntosColor.Punto
    let elegido: Bool

    var body: some View {
        VStack(spacing: 0) {
            Self.color(punto.color)
            Self.color(punto.queda)
        }
        .frame(width: 22, height: 28)
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(elegido ? Tema.cedro : .secondary.opacity(0.6), lineWidth: elegido ? 2.5 : 0.5))
        .contentShape(Rectangle())
    }

    private static func color(_ c: [Double]) -> Color { c.count == 3 ? Color(.sRGB, red: c[0], green: c[1], blue: c[2]) : .clear }
}

/// Encima de los deslizadores de la mezcla: los mismos, arrastrando sobre la foto.
struct MezclaDesdeLaFoto: View {
    var m: Modelo

    var body: some View {
        let l = m.arrastresOfrecidos
        if !l.isEmpty {
            HStack {
                Text("Desde la foto").foregroundStyle(.secondary)
                Spacer()
                ForEach(l) { que in
                    Toggle(que.nombre, isOn: Binding(get: { m.ajusteEnFoto == .color(que) }, set: { m.ajusteEnFoto = $0 ? .color(que) : nil }))
                        .toggleStyle(.button)
                        .controlSize(.small)
                        .help("Arrastra sobre la foto: mueve los deslizadores del color que hay debajo, hacia arriba más y hacia abajo menos.")
                }
            }
        }
    }
}
