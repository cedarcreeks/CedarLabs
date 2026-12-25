import AppKit
import CedarKit
import FujilinkKit
import FujilinkUI
import SwiftUI

/// Las fotos de una Fujifilm X por la wifi de la cámara (T059, DT087), con la vista de Fujilink (`FujilinkUI`, el mismo autor), en
/// la primera pestaña (T066, DT090).
/// Lo que se le puede decir a la cámara es la lista cerrada de Fujilink, sólo de lectura: aquí no se le habla. Cada foto que
/// llega, JPEG o RAF (T067), entra en la biblioteca; los vídeos se quedan en la carpeta, porque CedarLabs no los abre.
@Observable
@MainActor
final class FotosDeLaCamara {
    var enlace: LinkModel?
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
        if enLaCarpeta > 0 { l.append("\(enLaCarpeta) sólo en la carpeta (vídeo)") }
        if !fallos.isEmpty { l.append("\(fallos.count) no entraron en la biblioteca") }
        return l.isEmpty ? "Cada foto entra en la biblioteca al copiarse; los vídeos, sólo en la carpeta." : l.joined(separator: " · ")
    }
}

extension Modelo {
    static var carpetaCamara: URL {
        FileManager.default.urls(for: .picturesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("CedarLabs", isDirectory: true).appendingPathComponent("Cámara", isDirectory: true)
    }

    @discardableResult
    func preparaCamara() -> LinkModel {
        if let v = camara.enlace { return v }
        // Fujilink sale en inglés por defecto y copia a su carpeta; aquí, en español y a la de CedarLabs, salvo que se elija otra.
        UserDefaults.standard.register(defaults: [Tx.languageKey: Language.es.rawValue, "FujilinkFolder": Modelo.carpetaCamara.path])
        let v = LinkModel()
        v.onCopied = { [weak self] u in self?.llegaDeLaCamara(u) }
        camara.enlace = v
        return v
    }

    func abrirCamara() { espacio = .fujilink }

    /// Elegir una foto en la barra la enseña: en la pestaña de la cámara no se vería que ha pasado nada.
    func elegirEnLaBarra(_ id: Foto.ID?) {
        if espacio == .fujilink, id != nil { espacio = .darkroom }
        Task { await seleccionar(id) }
    }

    private func llegaDeLaCamara(_ u: URL) {
        guard ["jpg", "jpeg", "raf"].contains(u.pathExtension.lowercased()) else {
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
                entran([foto])
                miniatura(de: foto, sesion: s)
                camara.entradas += 1
            } catch { camara.fallos.append("\(u.lastPathComponent): \(error)") }
        }
    }

    /// Al cerrar la ventana de la app se deja lo que se esté haciendo y se despide de la cámara. Al cambiar de pestaña, no: volver a
    /// entrar pide ir otra vez al menú de la cámara, y se copia mientras se revela. Lo recuerda `BarraCamara`.
    func dejarLaCamara() {
        guard let v = camara.enlace else { return }
        if v.phase == .ready { Task { await v.disconnect() } } else { v.stop() }
    }
}

struct PestanaCamara: View {
    @Bindable var m: Modelo

    var body: some View {
        if let v = m.camara.enlace {
            VStack(spacing: 0) {
                CabeceraCamara(m: m, v: v)
                Divider()
                LinkView(model: v)
            }
            .onAppear { if let c = m.camara.carrete, !m.carretes.contains(where: { $0.id == c }) { m.camara.carrete = nil } }
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity).task { m.preparaCamara() }
        }
    }
}

/// La cámara sigue conectada y se está en otra pestaña: gasta su batería y deja el Mac sin internet, así que se dice.
struct BarraCamara: View {
    var m: Modelo

    var body: some View {
        if m.espacio != .fujilink, let v = m.camara.enlace { Conectada(m: m, v: v) }
    }

    private struct Conectada: View {
        var m: Modelo
        @ObservedObject var v: LinkModel

        var body: some View {
            if v.phase == .ready || v.phase == .copying {
                HStack(spacing: 10) {
                    Image(systemName: "camera").foregroundStyle(.secondary)
                    if v.phase == .copying {
                        ProgressView(value: v.copying.fraction).frame(maxWidth: 240)
                        Text("Copiando \(v.copying.index) de \(v.copying.of) de la \(v.camera)").font(.callout).monospacedDigit()
                    } else {
                        Text("\(v.camera) conectada: mientras, el Mac está sin internet y la cámara gasta batería.").font(.callout)
                    }
                    Spacer()
                    Button("Ver") { m.espacio = .fujilink }
                    if v.phase == .ready { Button("Desconectar") { Task { await v.disconnect() } } }
                }
                .padding(.horizontal, 14).padding(.vertical, 8)
                .background(.bar)
            }
        }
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
