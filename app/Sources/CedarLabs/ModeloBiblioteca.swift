import AppKit
import CedarKit
import SwiftUI

/// Por qué no se abre la biblioteca (T090).
struct ProblemaBiblioteca {
    let ruta: String
    let mensaje: String
    /// Dañada, o en su sitio hay otra cosa: se puede recuperar una copia o empezar otra. Si no, sólo volver a intentarlo.
    let danada: Bool
    var copias: [CopiaBiblioteca] = []
    var elegida: String?
    /// Lo que falló al recuperar.
    var error: String?

    init(ruta: String, _ e: any Error) {
        (self.ruta, mensaje) = (ruta, frase(e))
        danada = (e as? CedarError)?.tipo == .bibliotecaDanada
        guard danada else { return }
        do { copias = try BibliotecaMotor.copias(de: ruta) } catch { self.error = "Sus copias no se pueden mirar: \(error)" }
        elegida = copias.first?.id
    }
}

extension Modelo {
    /// Aparta la biblioteca dañada y abre la copia elegida, o una vacía si no se da ninguna.
    func recuperarBiblioteca(_ copia: CopiaBiblioteca?) {
        guard let p = problemaBiblioteca, p.danada else { return }
        do {
            let aparte = if let copia { try BibliotecaMotor.recuperar(copia, en: p.ruta) } else { try BibliotecaMotor.empezarDeNuevo(en: p.ruta) }
            abrirBiblioteca(p.ruta)
            guard problemaBiblioteca == nil, let aparte else { return }
            let que = copia.map { "Se ha recuperado la copia del \($0.titulo)" } ?? "Has empezado una biblioteca vacía"
            aviso = "\(que). La dañada sigue en su carpeta: «\((aparte as NSString).lastPathComponent)»."
        } catch { problemaBiblioteca?.error = frase(error) }
    }

    func reintentarBiblioteca() {
        guard let p = problemaBiblioteca else { return }
        abrirBiblioteca(p.ruta)
    }

    /// La copia de hoy, en segundo plano, al abrir la app o volver a ella. Un fallo se dice una vez al día.
    func copiarBibliotecaSiToca() async {
        let hoy = Date.now.formatted(.iso8601.year().month().day())
        guard let ruta = biblioteca?.ruta, diaDeLaCopia != hoy else { return }
        diaDeLaCopia = hoy
        do {
            try await Task.detached(priority: .utility) { _ = try BibliotecaMotor.copiarSiToca(ruta) }.value
        } catch let e as CedarError where e.tipo == .bibliotecaDanada {
            aviso = "La biblioteca se ha dañado (\(e)). Cierra CedarLabs y ábrela otra vez: te ofrecerá sus copias."
        } catch { aviso = "No se ha podido hacer la copia de hoy de la biblioteca: \(error)" }
    }
}

/// La hoja de una biblioteca que no se abre, y su copia de hoy al empezar. El guion la pide él.
struct CuidaBiblioteca: ViewModifier {
    let m: Modelo

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: Binding(get: { m.problemaBiblioteca != nil }, set: { _ in })) { HojaBiblioteca(m: m) }
            .task { if Guion.activo == nil { await m.copiarBibliotecaSiToca() } }
    }
}

/// Lo que sale en vez de una biblioteca vacía cuando la de verdad no se puede abrir.
struct HojaBiblioteca: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let p = m.problemaBiblioteca {
                Text(p.danada ? "La biblioteca está dañada" : "No se puede abrir la biblioteca").font(.headline)
                Text(p.danada
                     ? "La biblioteca guarda los revelados, no las fotos: tus ficheros siguen donde estaban."
                     : p.mensaje)
                    .fixedSize(horizontal: false, vertical: true)
                if p.danada {
                    if p.copias.isEmpty {
                        Text("No hay ninguna copia que recuperar.")
                    } else {
                        Picker("Copia", selection: Binding(get: { p.elegida }, set: { m.problemaBiblioteca?.elegida = $0 })) {
                            ForEach(p.copias) { c in Text(c.titulo).tag(Optional(c.id)) }
                        }
                        Text("Lo que hicieras después de esa copia no estará.").font(.caption).foregroundStyle(.secondary)
                    }
                    Text("Hagas lo que hagas, la dañada se guarda aparte, en su carpeta.").font(.caption).foregroundStyle(.secondary)
                    Text(p.mensaje).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if let e = p.error { Text(e).font(.caption).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true) }
                HStack {
                    Button("Enseñar en el Finder") { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: p.ruta)]) }
                    Spacer()
                    Button("Salir") { NSApp.terminate(nil) }
                    if p.danada {
                        Button("Empezar una vacía") { m.recuperarBiblioteca(nil) }
                        if let c = p.copias.first(where: { $0.id == p.elegida }) {
                            Button("Recuperar") { m.recuperarBiblioteca(c) }.keyboardShortcut(.defaultAction)
                        }
                    } else {
                        Button("Volver a intentar") { m.reintentarBiblioteca() }.keyboardShortcut(.defaultAction)
                    }
                }
            }
        }
        .padding(20)
        .frame(width: 520)
        .interactiveDismissDisabled()
    }
}
