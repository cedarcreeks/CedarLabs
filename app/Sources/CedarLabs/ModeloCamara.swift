import AppKit
import CedarKit
import FujilinkKit
import FujilinkUI
import SwiftUI

/// Las fotos de una Fujifilm X por la wifi de la cámara (T059, DT087), con la ventana de Fujilink (`FujilinkUI`, el mismo autor).
/// Lo que se le puede decir a la cámara es la lista cerrada de Fujilink, sólo de lectura: aquí no se le habla. Cada JPEG que
/// llega entra en la biblioteca; los RAW y los vídeos se quedan en la carpeta, porque CedarLabs no los abre todavía.
@Observable
@MainActor
final class FotosDeLaCamara {
    var ventana: LinkModel?
    /// El carrete en el que entran; `nil`, sueltas.
    var carrete: Int64?
    /// Lo que ha pasado con lo copiado desde que se abrió la app.
    var entradas = 0
    var enLaCarpeta = 0
    var fallos: [String] = []
    /// De una en una y en el orden en que llegan.
    @ObservationIgnored var cola: Task<Void, Never>?

    var resumen: String {
        var l: [String] = []
        if entradas > 0 { l.append(entradas == 1 ? "1 en la biblioteca" : "\(entradas) en la biblioteca") }
        if enLaCarpeta > 0 { l.append("\(enLaCarpeta) sólo en la carpeta (RAW o vídeo)") }
        if !fallos.isEmpty { l.append("\(fallos.count) no entraron en la biblioteca") }
        return l.isEmpty ? "Cada JPEG entra en la biblioteca al copiarse; los RAW y los vídeos, sólo en la carpeta." : l.joined(separator: " · ")
    }
}

extension Modelo {
    /// La app que se baja de Releases no ofrece la cámara hasta que Fujilink se haya probado con una de verdad (T059): es la
    /// misma condición que pone Fujilink para tener descarga. `instalador.sh` la apaga en el `Info.plist`.
    static let sinCamara = Bundle.main.object(forInfoDictionaryKey: "CedarSinCamara") as? Bool ?? false

    static var carpetaCamara: URL {
        FileManager.default.urls(for: .picturesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("CedarLabs", isDirectory: true).appendingPathComponent("Cámara", isDirectory: true)
    }

    @discardableResult
    func preparaCamara() -> LinkModel {
        if let v = camara.ventana { return v }
        // Fujilink sale en inglés por defecto y copia a su carpeta; aquí, en español y a la de CedarLabs, salvo que se elija otra.
        UserDefaults.standard.register(defaults: [Tx.languageKey: Language.es.rawValue, "FujilinkFolder": Modelo.carpetaCamara.path])
        let v = LinkModel()
        v.onCopied = { [weak self] u in self?.llegaDeLaCamara(u) }
        camara.ventana = v
        return v
    }

    func abrirCamara() {
        guard !Modelo.sinCamara else { return }
        preparaCamara()
        if let c = camara.carrete, !carretes.contains(where: { $0.id == c }) { camara.carrete = nil }
        hojaCamara = true
    }

    private func llegaDeLaCamara(_ u: URL) {
        guard ["jpg", "jpeg"].contains(u.pathExtension.lowercased()) else {
            camara.enLaCarpeta += 1
            return
        }
        let antes = camara.cola, carrete = camara.carrete
        camara.cola = Task {
            await antes?.value
            do {
                guard let b = biblioteca else { throw CedarError(codigo: 99, mensaje: "sin biblioteca") }
                let s = try await Revelador.abrir(u.path)
                let foto = try b.anadir(s, carrete: carrete)
                recargarBiblioteca()
                miniatura(de: foto, sesion: s)
                camara.entradas += 1
            } catch { camara.fallos.append("\(u.lastPathComponent): \(error)") }
        }
    }

    /// Al cerrar la ventana se deja lo que se esté haciendo y se despide de la cámara: abierta y sin mirar, le gasta la batería.
    func dejarLaCamara() {
        guard let v = camara.ventana else { return }
        if v.phase == .ready { Task { await v.disconnect() } } else { v.stop() }
    }
}

struct VentanaCamara: View {
    @Bindable var m: Modelo

    var body: some View {
        Group {
            if Modelo.sinCamara {
                Text("Copiar de la cámara todavía no está en esta versión.").foregroundStyle(.secondary)
            } else if let v = m.camara.ventana {
                VStack(spacing: 0) {
                    CabeceraCamara(m: m, v: v)
                    Divider()
                    LinkView(model: v)
                }
            } else {
                // Abierta sin pasar por `abrirCamara` (al restaurar ventanas): se prepara aquí.
                ProgressView().task { m.preparaCamara() }
            }
        }
        .frame(minWidth: 820, minHeight: 600)
        .onDisappear { m.dejarLaCamara() }
    }
}

private struct CabeceraCamara: View {
    @Bindable var m: Modelo
    @ObservedObject var v: LinkModel

    var body: some View {
        @Bindable var c = m.camara
        HStack(spacing: 12) {
            Image(systemName: "camera").foregroundStyle(.secondary)
            Picker("Entran en", selection: $c.carrete) {
                Text("Sueltas").tag(Int64?.none)
                ForEach(m.carretes) { r in Text(r.name).tag(Int64?.some(r.id)) }
            }
            .frame(maxWidth: 360)
            .disabled(v.phase == .copying)
            Button("Nuevo carrete…") { m.espacio = .studio; m.nuevoCarrete() }.disabled(v.phase == .copying)
            Spacer()
            Text(c.resumen).font(.callout).foregroundStyle(.secondary).help(c.fallos.joined(separator: "\n"))
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
    }
}
