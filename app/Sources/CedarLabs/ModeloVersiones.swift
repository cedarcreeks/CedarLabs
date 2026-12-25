import CedarKit
import Foundation

/// La hoja de una versión (E5): el nombre de una nueva, copia de la actual, o el nuevo nombre de una que existe.
struct BorradorVersion: Equatable {
    enum Modo: Equatable { case nueva, renombrar(Int64) }
    let foto: Int64
    let modo: Modo
    var texto: String
    var error: String?
}

/// Las versiones de la foto activa (I13.3, E5; A7): crear una copia de la actual, renombrar, elegir y borrar. Lo guarda el
/// motor; aquí, pedirlo y poner al día lo que se ve. No entran en el deshacer: cambiar de versión ya vacía el de la foto, y
/// borrar se confirma antes (§33).
extension Modelo {
    /// Una foto sin revelar aún no tiene versiones: la primera nace con su primer ajuste.
    var puedeVersionar: Bool { versionActual != nil }

    /// «Nueva versión…»: propone el primer «Versión N» libre.
    func pedirNuevaVersion() {
        guard let id = seleccion, puedeVersionar else { return }
        let usados = Set(versiones.map(\.name))
        var n = versiones.count + 1
        while usados.contains("Versión \(n)") { n += 1 }
        hojaVersion = BorradorVersion(foto: id, modo: .nueva, texto: "Versión \(n)")
    }

    /// «Renombrar la versión…»: la actual, con su nombre para editarlo.
    func pedirRenombrarVersion() {
        guard let id = seleccion, let v = versionActual else { return }
        hojaVersion = BorradorVersion(foto: id, modo: .renombrar(v.id), texto: v.name)
    }

    /// Guarda lo de la hoja. Un nombre vacío o repetido lo rechaza el motor: se dice en la hoja y no cambia nada.
    func guardarHojaVersion() {
        guard hayFoto, let h = hojaVersion, let b = biblioteca, h.foto == seleccion else { return }
        do {
            switch h.modo {
            case .nueva:
                // La copia es el documento guardado de la actual, el que se está viendo: cada cambio se guarda al hacerse.
                let d = documento
                _ = try b.crearVersion(foto: h.foto, nombre: h.texto, d)
                hojaVersion = nil
                cambiarDeVersion(documento: d, foto: h.foto)
            case .renombrar(let v):
                try b.renombrarVersion(v, nombre: h.texto)
                hojaVersion = nil
                releerVersiones()
            }
        } catch { hojaVersion?.error = frase(error) }
    }

    /// Pide confirmar el borrado de una versión. La actual no se borra (el motor tampoco lo deja): se dice, sin preguntar.
    func pedirBorrarVersion(_ v: VersionFoto) {
        if v.id == versionActual?.id {
            aviso = "«\(v.name)» es la versión actual: elige otra antes de borrarla."
            return
        }
        versionABorrar = v
    }

    /// Borra la versión ya confirmada. La actual, y con ella lo que se ve, no cambia.
    func borrarVersion(_ v: VersionFoto) {
        versionABorrar = nil
        guard let b = biblioteca else { return }
        do { try b.borrarVersion(v.id) } catch { aviso = "No se pudo borrar la versión «\(v.name)»: \(error)" }
        releerVersiones()
    }
}
