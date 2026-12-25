import AppKit
import CedarKit

/// Copiar la foto revelada al portapapeles del Mac (T095, DT138).
extension Modelo {
    /// ⌥⌘C: la activa, como se ve, para pegarla en otro programa. Si falla, lo que hubiera copiado sigue ahí.
    func copiarFoto() {
        guard let sesion = revelador?.sesion, let id = seleccion, !copiandoFoto else { return }
        let nombre = fotos.first { $0.id == id }?.nombre ?? "la foto", doc = documento, antes = portapapelesMac.changeCount
        copiandoFoto = true
        notar("Copiando «\(nombre)»…", dura: nil)
        Task {
            defer { copiandoFoto = false }
            do {
                let png = try await Task.detached(priority: .userInitiated) { try FotoCopiada.png(sesion, doc) }.value
                // Lo que se copió después es lo que se espera pegar.
                guard portapapelesMac.changeCount == antes else { return notar("«\(nombre)» no se copió: has copiado otra cosa mientras") }
                portapapelesMac.clearContents()
                guard portapapelesMac.setData(png, forType: .png) else { throw CedarError(codigo: 99, mensaje: "macOS no la ha aceptado") }
                notar("Copiada «\(nombre)»")
            } catch {
                nota = nil
                aviso = "No se copió «\(nombre)»: \(error)"
            }
        }
    }

    /// Una nota breve abajo, que se va sola; con `dura` nula, hasta la siguiente.
    func notar(_ t: String, dura: Double? = 2.5) {
        nota = t
        notasDadas += 1
        guard let dura else { return }
        let n = notasDadas
        Task {
            try? await Task.sleep(for: .seconds(dura))
            if n == notasDadas { nota = nil }
        }
    }
}
