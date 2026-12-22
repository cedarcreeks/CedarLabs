import AppKit
import CedarDesignSystem
import CedarKit
import Observation
import SwiftUI

/// Si un control del inspector es el elegido (T046, DT075). La lee sólo su fondo: elegir otro no vuelve a evaluar ningún
/// deslizador, y moverlo con las flechas, sólo el suyo (B4).
@MainActor @Observable final class MarcaControl { var elegido = false }

/// El fondo de la fila de un control: dice de quién es la fila (para los clics) y la resalta si es el elegido.
struct FondoElegido: View {
    let m: Modelo
    let id: String
    var body: some View {
        FilaDeControl(m: m, id: id)
        if m.marca(id).elegido {
            RoundedRectangle(cornerRadius: 6).fill(Tema.cedro.opacity(0.18))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Tema.cedro.opacity(0.9)))
        }
    }
}

/// La fila de un control, para saber cuál se pulsa. Los gestos de SwiftUI no valen (medido el 22-dic con el guion): pulsar el
/// pomo sin moverlo no avisa (`onEditingChanged` espera a que cambie el valor), y el clic en el nombre no llegaba.
struct FilaDeControl: NSViewRepresentable {
    final class Vista: NSView {
        var id = ""
        override func hitTest(_ p: NSPoint) -> NSView? { nil }
    }
    let m: Modelo
    let id: String
    func makeNSView(context: Context) -> Vista {
        let v = Vista()
        m.filas.add(v)
        m.vigilarClics()
        return v
    }
    func updateNSView(_ v: Vista, context: Context) { v.id = id }
}

/// Lleva a la vista el control que se elige con ↑ y ↓ (con un clic no: el panel se movería bajo el ratón). Aparte del
/// inspector, para que elegir no lo vuelva a evaluar.
struct SeguirElegido: View {
    var m: Modelo
    let proxy: ScrollViewProxy
    var body: some View {
        Color.clear.onChange(of: m.controlATraer) { _, id in if let id { proxy.scrollTo(id) } }
    }
}

/// Los deslizadores con las flechas (T046, DT075): un clic elige un control; ← y → lo mueven un paso, el más fino que tiene
/// (⇧, diez); ↑ y ↓ pasan al de encima o al de debajo, y Esc o un clic en la foto lo sueltan. Sin ninguno elegido, ← y →
/// siguen siendo la foto anterior y la siguiente.
extension Modelo {
    /// Los dos deslizadores que no son controles del motor: la cantidad del preset y el ángulo del recorte.
    static let idCantidad = "preset.cantidad", idAngulo = "recorte.angulo"
    static let ayudaFlechas = "Un clic lo elige: ← y → lo mueven un paso (⇧, diez), ↑ y ↓ cambian de control y Esc lo suelta."

    /// Una pulsación de ← o →: lo que había antes, para dejar un solo paso de deshacer aunque la tecla se mantenga.
    struct Pulsacion {
        let id: String
        let antes: Documento
        var cierre: Task<Void, Never>?
    }

    func marca(_ id: String) -> MarcaControl {
        if let x = marcas[id] { return x }
        let x = MarcaControl()
        marcas[id] = x
        return x
    }

    func elegirControl(_ id: String?, traer: Bool = false) {
        controlATraer = traer ? id : nil
        guard id != controlElegido else { return }
        acabarPulsacion()
        if let a = controlElegido { marca(a).elegido = false }
        controlElegido = id
        if let id { marca(id).elegido = true }
        if let v = monitorFlechas, id == nil {
            NSEvent.removeMonitor(v)
            monitorFlechas = nil
        } else if monitorFlechas == nil, id != nil {
            // Antes que la barra de menús, que tiene ← y → para cambiar de foto (como `teclasRecorte`).
            monitorFlechas = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] e in
                let suyo = MainActor.assumeIsolated { self?.eventoConElegido(e) ?? false }
                return suyo ? nil : e
            }
        }
    }

    /// Un clic en la fila de un control lo elige; en la foto o a su alrededor, lo suelta. El clic sigue su camino: mueve el
    /// deslizador, restablece con el segundo o arrastra la foto, como siempre.
    func vigilarClics() {
        guard monitorClics == nil else { return }
        monitorClics = NSEvent.addLocalMonitorForEvents(matching: .leftMouseDown) { [weak self] e in
            MainActor.assumeIsolated { self?.clic(e) }
            return e
        }
    }

    private func clic(_ e: NSEvent) {
        guard espacio == .darkroom, revelado != nil, let w = e.window, w.attachedSheet == nil else { return }
        acabarPulsacion()
        let p = e.locationInWindow
        // `visibleRect` de una vista que no recorta puede ser mayor que ella (macOS 14): también dentro de `bounds`.
        if let f = filas.allObjects.first(where: {
            let q = $0.convert(p, from: nil)
            return $0.window === w && $0.bounds.contains(q) && $0.visibleRect.contains(q)
        }) {
            elegirControl(f.id)
        } else {
            var v = w.contentView.flatMap { $0.hitTest($0.superview?.convert(p, from: nil) ?? p) }
            while let x = v, !(x is NSScrollView) { v = x.superview }
            if (v as? NSScrollView)?.documentView is LienzoVisor { elegirControl(nil) }
        }
    }

    /// Los controles que se ven en el inspector, de arriba abajo: por donde pasan ↑ y ↓.
    var ajustablesVisibles: [String] {
        guard revelado != nil else { return [] }
        func de(_ s: SeccionInspector) -> [String] {
            guard desplegadas.contains(s.id) else { return [] }
            return (s.controles.filter(\.esencial) + (masDesplegadas.contains(s.id) ? s.controles.filter { !$0.esencial } : [])).map(\.id)
        }
        return secciones.filter(\.interpretacion).flatMap(de) + (vistaRecorte == nil ? [] : [Self.idAngulo])
            + (presetVigente == nil ? [] : [Self.idCantidad]) + secciones.filter { !$0.interpretacion }.flatMap(de)
    }

    /// Una tecla con un control elegido; devuelve si era suyo (y entonces no llega a nadie más).
    private func eventoConElegido(_ e: NSEvent) -> Bool {
        switch e.type {
        case .keyUp:
            guard pulsacion != nil, e.keyCode == 123 || e.keyCode == 124 else { return false }
            acabarPulsacion()
            return true
        default: return teclaConElegido(e)
        }
    }

    private func teclaConElegido(_ e: NSEvent) -> Bool {
        guard let id = controlElegido, espacio == .darkroom, !hojaDelante, let w = e.window, w.attachedSheet == nil, !w.isSheet
        else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .option, .control]), ajustablesVisibles.contains(id) else {
            acabarPulsacion()
            return false
        }
        let pasos = mods.contains(.shift) ? 10.0 : 1.0
        switch e.keyCode {
        case 123: moverElegido(-pasos)
        case 124: moverElegido(pasos)
        case 125: elegirVecino(1)
        case 126: elegirVecino(-1)
        case 53: elegirControl(nil)
        default:
            acabarPulsacion()
            return false
        }
        return true
    }

    /// El control de encima o el de debajo; en los extremos, se queda.
    private func elegirVecino(_ n: Int) {
        let l = ajustablesVisibles
        guard let id = controlElegido, let i = l.firstIndex(of: id), l.indices.contains(i + n) else { return }
        elegirControl(l[i + n], traer: true)
    }

    /// Mueve el elegido `pasos` pasos, como un arrastre: se ve al momento, y al soltar la tecla queda un paso de deshacer.
    private func moverElegido(_ pasos: Double) {
        guard let id = controlElegido else { return }
        if pulsacion == nil { pulsacion = Pulsacion(id: id, antes: documento) }
        switch id {
        case Self.idCantidad:
            if let p = presetVigente { previsualizarCantidad(min(max(p.cantidad.rounded() + pasos, 0), 200)) }
        case Self.idAngulo:
            // Una décima de grado: a la mitad de tamaño de una foto de 35 mm a 3200 ppp, 4 píxeles de lado a lado.
            if let v = vistaRecorte { anguloRecorte(((v.angulo * 10).rounded() + pasos) / 10) }
        default:
            if let c = control(id) { previsualizar(c, enseñado: c.cuantizar(enseñado(c) + pasos * c.paso)) }
        }
        // Si la tecla se suelta fuera de la app no llega su «arriba»: el paso se cierra solo. Más que la espera más larga de
        // la repetición de macOS (unos 2 s), para no partir en dos una tecla mantenida.
        pulsacion?.cierre?.cancel()
        pulsacion?.cierre = Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.5))
            if !Task.isCancelled { self?.acabarPulsacion() }
        }
    }

    private func control(_ id: String) -> ControlInspector? { secciones.lazy.flatMap(\.controles).first { $0.id == id } }

    /// La tecla se soltó, o llega otra cosa: el paso de deshacer, y se guarda.
    func acabarPulsacion() {
        guard let p = pulsacion else { return }
        p.cierre?.cancel()
        pulsacion = nil
        switch p.id {
        case Self.idCantidad: confirmarCantidad(desde: p.antes)
        case Self.idAngulo: terminarGestoRecorte()
        default: if let c = control(p.id) { confirmar(c, desde: p.antes) } else { confirmar(documento, desde: p.antes, nombre: p.id) }
        }
    }
}
