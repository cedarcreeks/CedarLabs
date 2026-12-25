import AppKit
import CedarKit
import SwiftUI

/// El cuentagotas que está en la mano: qué se elige con el siguiente clic en la foto.
enum Cuentagotas: Equatable {
    /// La base de la película (D7).
    case base
    /// El punto gris de un negativo color (B1).
    case gris
    /// El balance de blancos (T079).
    case balance
    /// Un color para cambiarlo (T081).
    case color

    var instrucciones: String {
        switch self {
        case .base: "Pulsa en un trozo de película sin exponer · Esc lo suelta"
        case .gris, .balance: "Pulsa sobre algo que deba salir gris · Esc lo suelta"
        case .color: "Pulsa sobre el color que quieras cambiar · Esc lo suelta"
        }
    }
}

/// El último balance puesto con el cuentagotas o solo: qué cambió, y cuánto se aplica (de 0 a 100).
struct BalancePuesto: Equatable {
    let foto: Foto.ID
    let nombre: String
    let antes: DocumentoRevelado
    /// El documento con todo el cambio.
    let entero: DocumentoRevelado
    /// Cuánto color le queda a lo pinchado, de 0 a 1, si la dominante no cabía en los topes.
    let resto: Double?
    var cantidad: Double
    /// Lo que dejó: si el documento ya es otro, no hay cantidad que ofrecer.
    var despues: Documento
}

/// Lo que la foto se pone sola (T079, DT111). Medir lo hace el motor (`automatico.rs`); aquí, los pasos de deshacer, el cuentagotas y
/// cuánto del balance se aplica.
extension Modelo {
    static let idBalance = "balance.cantidad"

    /// Lo que dice el visor con un cuentagotas en la mano: qué pulsar, o por qué no valió lo último.
    var letreroCuentagotas: String? {
        guard let c = cuentagotas, !herramientaRecorte else { return nil }
        if let n = notaCuentagotas { return n }
        guard let lado = ladoCuentagotas else { return c.instrucciones }
        return "Pulsa sobre algo que deba salir gris · Mide \(lado) × \(lado) píxeles: con [ menos, con ] más · Esc lo suelta"
    }

    /// Por qué no se ofrece en esta foto, si no se ofrece: para apagar el botón y decirlo.
    func motivoSinAutomatico(_ que: Automatico) -> String? {
        guard let material = materialRevelado else { return "Sólo en el proceso de revelado de 0.2 en adelante." }
        return que.motivo(en: material)
    }

    /// La luz, el balance o la mezcla, solos, en la foto que se ve: un paso de deshacer.
    func automatico(_ que: Automatico) {
        guard motivoSinAutomatico(que) == nil, let r = revelado, let s = revelador?.sesion, let id = seleccion else { return }
        acabarPulsacion()
        let anterior = documento
        Task {
            do {
                let d = try await Task.detached(priority: .userInitiated) { try s.automatico(que, en: r) }.value
                guard seleccion == id, documento == anterior else { return }
                confirmar(.proceso2(d), desde: anterior, nombre: que.nombre)
                // Cuánto del balance se aplica, si lo ha movido: la luz se queda como la puso.
                if que == .balance || (que == .luzYBalance && (try? d.conBalance(parcial: 0, desde: r)) != d) {
                    ofrecerBalance(id, que.nombre, antes: r, entero: d, resto: nil)
                }
            } catch { aviso = frase(error) }
        }
    }

    // MARK: El cuentagotas del balance

    /// La W: el cuentagotas del balance; en un negativo color, el del punto gris, que es el que corrige su conversión.
    var cuentagotasDelColor: Cuentagotas? {
        switch materialRevelado {
        case nil, "negative_bw": nil
        case "negative_colour": .gris
        default: .balance
        }
    }

    func alternarCuentagotasDelColor() {
        guard let c = cuentagotasDelColor else { return }
        cuentagotas = cuentagotas == c ? nil : c
    }

    /// Lo que mide el del balance, mientras está en la mano; `nil` con otro, que mide lo suyo.
    var parteCuentagotas: Double { let p = SesionMotor.partesCuentagotas; return p[min(max(tamanoCuentagotas, 0), p.count - 1)] }
    var ladoCuentagotas: Int? { cuentagotas == .balance ? try? sesionMotor?.ladoCuentagotas(parteCuentagotas) : nil }

    /// Un tamaño más o menos, hasta los topes.
    func cambiarCuentagotas(_ n: Int) {
        tamanoCuentagotas = min(max(tamanoCuentagotas + n, 0), SesionMotor.partesCuentagotas.count - 1)
        notaCuentagotas = nil
    }

    /// Esc suelta el cuentagotas, y [ y ] cambian lo que mide el del balance; devuelve si la tecla era suya.
    func teclaCuentagotas(_ e: NSEvent) -> Bool {
        // Como con el pincel: se mira la letra, que en un teclado español va con ⌥.
        let cambia = cuentagotas == .balance && !e.modifierFlags.contains(.command) ? ["[": -1, "]": 1][e.characters ?? ""] : nil
        guard e.keyCode == 53 || cambia != nil, cuentagotas != nil, espacio == .darkroom, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil
        else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        if let n = cambia { cambiarCuentagotas(n) } else { cuentagotas = nil }
        return true
    }

    /// El clic del cuentagotas del balance, en (`x`, `y`) de 0 a 1 sobre la imagen. Si ahí no se puede leer un color, lo dice sobre la
    /// foto y sigue en la mano; si vale, se suelta y es un paso de deshacer.
    func elegirBalance(x: Double, y: Double) {
        guard let r = revelado, let s = revelador?.sesion, let id = seleccion else { return }
        let anterior = documento, parte = parteCuentagotas
        Task {
            do {
                let b = try await Task.detached(priority: .userInitiated) { try s.elegirBalance(r, x: x, y: y, parte: parte) }.value
                guard seleccion == id, documento == anterior, cuentagotas == .balance else { return }
                cuentagotas = nil
                let nombre = "Balance con el cuentagotas"
                confirmar(.proceso2(b.documento), desde: anterior, nombre: nombre)
                ofrecerBalance(id, nombre, antes: r, entero: b.documento, resto: b.resto)
            } catch {
                guard seleccion == id, cuentagotas == .balance else { return }
                notaCuentagotas = frase(error).prefix(1).uppercased() + frase(error).dropFirst()
            }
        }
    }

    /// Vuelve al balance de la cámara, o del escaneo: un paso de deshacer.
    func balanceOriginal() {
        guard let r = revelado, !r.balanceOriginal else { return }
        do {
            confirmar(.proceso2(try r.conBalanceOriginal()), desde: documento, nombre: "Balance original")
            balancePuesto = nil
        } catch { aviso = frase(error) }
    }

    // MARK: Cuánto se aplica

    /// El balance puesto, mientras el documento sea el que dejó.
    var balanceVigente: BalancePuesto? {
        guard let p = balancePuesto, p.foto == seleccion, documento == p.despues else { return nil }
        return p
    }

    private func ofrecerBalance(_ foto: Foto.ID, _ nombre: String, antes: DocumentoRevelado, entero: DocumentoRevelado, resto: Double?) {
        // Si ya era ése, o la biblioteca no lo aceptó y `confirmar` volvió al anterior, no hay cantidad que ofrecer.
        let vale = antes != entero && documento == .proceso2(entero)
        balancePuesto = vale ? BalancePuesto(foto: foto, nombre: nombre, antes: antes, entero: entero, resto: resto, cantidad: 100,
                                             despues: documento) : nil
    }

    /// Mientras se arrastra la cantidad: sin deshacer ni guardar.
    func previsualizarBalance(_ cantidad: Double) {
        guard var p = balanceVigente else { return }
        do {
            let d = Documento.proceso2(try p.entero.conBalance(parcial: cantidad / 100, desde: p.antes))
            (p.cantidad, p.despues) = (cantidad, d)
            balancePuesto = p
            previsualizar(d)
        } catch { aviso = frase(error) }
    }

    /// Al soltarla: un paso de deshacer, y se guarda.
    func confirmarBalance(desde anterior: Documento) {
        guard let p = balancePuesto else { return }
        confirmar(documento, desde: anterior, nombre: "Cantidad: \(p.nombre)")
        if documento != p.despues { balancePuesto = nil }
    }
}

// MARK: En varias

extension Modelo {
    /// En Studio, todas las elegidas; en Darkroom, la que se ve: como las teclas de elegir (T078).
    func tituloAutomatico(_ que: Automatico) -> String {
        let n = fotosAMarcar.count, titulo = que == .luz ? "Luz automática" : que.nombre
        return n > 1 ? "\(titulo) en las \(n) elegidas" : titulo
    }

    func puedeAutomatico(_ que: Automatico) -> Bool {
        guard medidaEnLote == nil, !hojaDelante else { return false }
        return fotosAMarcar.count > 1 || (fotosAMarcar.first?.id == seleccion && motivoSinAutomatico(que) == nil && hayFoto)
    }

    /// En la que se ve o en las elegidas, cada una con su medida y todas en un paso de deshacer.
    func automaticoEnLasElegidas(_ que: Automatico) {
        guard puedeAutomatico(que) else { return }
        if fotosAMarcar.count > 1 { medirEnLote(.automatico(que), fotosAMarcar) } else { automatico(que) }
    }
}

// MARK: Vistas

/// «Auto», encima de los deslizadores de la luz.
struct AutoDeLaLuz: View {
    var m: Modelo

    var body: some View {
        let motivo = m.motivoSinAutomatico(.luz)
        HStack {
            boton(motivo)
            Button("Auto con el balance") { m.automatico(.luzYBalance) }
                .disabled(motivo != nil)
                .help(motivo ?? "La luz y, si la foto tira claramente a un color, también el balance de blancos (⌥⇧A). Si el color es a propósito, como el de una receta de la cámara, usa «Auto». Se deshace con ⌘Z.")
        }
    }

    private func boton(_ motivo: String?) -> some View {
        Button("Auto") { m.automatico(.luz) }
            .disabled(motivo != nil)
            .help(motivo ?? "Pone la exposición y los tonos según lo que hay dentro del recorte (⇧A). Está hecho para un RAW: una foto que la cámara ya reveló puede salir más plana. Se deshace con ⌘Z.")
    }
}

/// Encima de la temperatura y el matiz: solo, con el cuentagotas o el de la cámara, y cuánto se aplica.
struct BalanceDeBlancos: View {
    var m: Modelo
    @Estado private var antes: Documento?

    var body: some View {
        let motivo = m.motivoSinAutomatico(.balance), negativo = m.materialRevelado == "negative_colour"
        HStack {
            Button("Auto") { m.automatico(.balance) }
                .disabled(motivo != nil)
                .accessibilityLabel("Balance automático")
                .help(motivo ?? "Pone gris la media de lo que tiene poco color, dentro del recorte. Una foto toda de un color, como un bosque, la equivoca: ahí, el cuentagotas.")
            Toggle(isOn: Binding(get: { m.cuentagotas != nil && m.cuentagotas == m.cuentagotasDelColor }, set: { _ in m.alternarCuentagotasDelColor() })) {
                Label(negativo ? "Elegir el gris" : "Elegir un gris", systemImage: "eyedropper")
            }
            .toggleStyle(.button)
            .help("Pulsa en la foto sobre algo que deba salir gris: una pared, el asfalto, una camisa blanca que no esté quemada (W).")
            Spacer()
            Button("Quitar") { m.balanceOriginal() }
                .disabled(m.revelado?.balanceOriginal != false)
                .help(m.materialRevelado == "digital" ? "Vuelve al balance de la cámara." : "Vuelve al balance del escaneo.")
        }
        if let lado = m.ladoCuentagotas {
            Stepper("Mide \(lado) × \(lado) píxeles", onIncrement: m.tamanoCuentagotas < SesionMotor.partesCuentagotas.count - 1 ? { m.cambiarCuentagotas(1) } : nil,
                    onDecrement: m.tamanoCuentagotas > 0 ? { m.cambiarCuentagotas(-1) } : nil)
                .help("Cuánta foto promedia el cuentagotas; también con las teclas [ y ]. Un cuadro pequeño sirve para algo pequeño, y en uno grande el grano pesa menos.")
        }
        if let p = m.balanceVigente {
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text("Cuánto se aplica")
                    Spacer()
                    Text("\(Int(p.cantidad.rounded())) %").font(.body.monospacedDigit()).foregroundStyle(.secondary)
                }
                Slider(value: Binding(get: { m.balanceVigente?.cantidad ?? 100 }, set: { m.previsualizarBalance($0.rounded()) }), in: 0...100) { editando in
                    if editando { antes = m.documento } else if let a = antes {
                        m.confirmarBalance(desde: a)
                        antes = nil
                    }
                }
                .labelsHidden()
                .accessibilityLabel("Cuánto del balance se aplica")
                if let r = p.resto {
                    Text("Queda un \(Int((r * 100).rounded())) % de color: la dominante no cabe en los topes de la temperatura y el matiz.")
                        .font(.caption).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(FondoElegido(m: m, id: Modelo.idBalance))
            .id(Modelo.idBalance)
            .help("100 %: el gris sale gris. Menos deja parte de la luz que había. " + Modelo.ayudaFlechas)
        }
    }
}

/// «Auto», encima de la mezcla del blanco y negro.
struct MezclaAutomatica: View {
    var m: Modelo

    var body: some View {
        Button("Auto") { m.automatico(.mezcla) }
            .disabled(m.motivoSinAutomatico(.mezcla) != nil)
            .accessibilityLabel("Mezcla automática")
            .help("Reparte la mezcla según los colores que hay en la foto, para separar los tonos, y la pone en blanco y negro.")
    }
}
