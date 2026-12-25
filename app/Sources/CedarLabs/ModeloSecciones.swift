import CedarKit
import SwiftUI

/// Apagar, encender y restablecer una sección del revelado (T083, DT115). Qué cuenta y qué no es del motor; aquí, un paso de deshacer
/// por gesto y decir qué falta al exportar.
extension Modelo {
    func ponerEstadoSecciones() {
        let e = (try? revelado?.estadoSecciones()) ?? [:]
        if e != estadoSecciones { estadoSecciones = e }
        let apagadas = Set(e.filter(\.value.apagada).keys)
        if apagadas != seccionesApagadas { seccionesApagadas = apagadas }
    }

    func seccionApagada(_ id: String) -> Bool { seccionesApagadas.contains(id) }

    /// La sección de un control, si está apagada.
    func apagadaLaDe(_ c: ControlInspector) -> Bool {
        seccionApagada(ControlInspector.esDePunto(c.id) ? Self.seccionPuntos : seccionDeControl[c.id] ?? "")
    }

    func alternarSeccion(_ id: String) { cambiarSeccion(seccionApagada(id) ? .encender : .apagar, id) }

    func cambiarSeccion(_ orden: OrdenSeccion, _ id: String) {
        acabarPulsacion()
        guard let r = revelado, let i = info else { return }
        let titulo = tituloDeSeccion(id)
        let nombre = switch orden {
        case .apagar: "Apagar «\(titulo)»"
        case .encender: "Encender «\(titulo)»"
        case .restablecer: "Restablecer «\(titulo)»"
        }
        do { confirmar(.proceso2(try r.seccion(orden, id, ancho: i.width, alto: i.height)), desde: documento, nombre: nombre) } catch {
            aviso = "\(nombre): \(frase(error))"
        }
    }

    func tituloDeSeccion(_ id: String) -> String { secciones.first { $0.id == id }?.titulo ?? id }

    /// Las secciones apagadas de la foto activa, en el orden del inspector.
    var titulosApagados: [String] { secciones.filter { seccionApagada($0.id) }.map(\.titulo) }

    /// Lo que la hoja de exportar dice de lo que no va a salir.
    func notaDeApagadas(soloLaActiva: Bool, conApagadas n: Int) -> String? {
        soloLaActiva || fotosElegidas.count == 1 ? NotaDeApagadas.una(titulosApagados) : NotaDeApagadas.varias(n, de: fotosElegidas.count)
    }
}

/// El título de una sección y, si lleva algo, volverla a cero y el ojo que la apaga: se ven también con la sección plegada.
struct CabeceraSeccion: View {
    var m: Modelo
    let s: SeccionInspector

    var body: some View {
        let e = m.estadoSecciones[s.id], apagada = e?.apagada == true
        HStack(spacing: 8) {
            Text(s.titulo).font(.headline).foregroundStyle(apagada ? .secondary : .primary)
            if apagada { Text("apagada").font(.caption).foregroundStyle(.secondary) }
            Spacer(minLength: 0)
            if e?.tocada == true || apagada {
                boton("Restablecer «\(s.titulo)»", "arrow.counterclockwise", "Todo lo de «\(s.titulo)», por defecto.") { m.cambiarSeccion(.restablecer, s.id) }
                boton(apagada ? "Encender «\(s.titulo)»" : "Apagar «\(s.titulo)»", apagada ? "eye.slash" : "eye",
                      apagada ? "Está apagada: guarda sus valores, y la foto se ve y se exporta sin ella. Cambiar algo suyo también la enciende."
                          : "Ver la foto sin «\(s.titulo)». Sus valores se guardan.") { m.alternarSeccion(s.id) }
            }
        }
    }

    private func boton(_ nombre: String, _ simbolo: String, _ ayuda: String, _ hacer: @escaping () -> Void) -> some View {
        Button(action: hacer) { Image(systemName: simbolo).frame(width: 18, height: 16).contentShape(Rectangle()) }
            .buttonStyle(.borderless)
            .foregroundStyle(.secondary)
            .accessibilityLabel(nombre)
            .help(ayuda)
    }
}
