import AppKit
import CedarKit
import SwiftUI
import UniformTypeIdentifiers

/// Los presets de Lightroom y de Camera Raw (T047, DT077): importarlos, aplicarlos y escribir los nuestros para allí.
extension Modelo {
    var carpetaPresets: CarpetaPresets? { biblioteca.map { CarpetaPresets(URL(fileURLWithPath: $0.ruta).deletingLastPathComponent().appendingPathComponent("Presets", isDirectory: true)) } }

    /// Los grupos de los importados, en orden.
    var gruposImportados: [String] { presetsImportados.reduce(into: []) { if $0.last != $1.grupo { $0.append($1.grupo) } } }

    /// Lee la carpeta fuera del hilo principal. Un fichero que no se entiende se dice y no quita los demás.
    func cargarPresetsImportados() async {
        guard let c = carpetaPresets else { return }
        let (lista, fallos) = await Task.detached { c.lista() }.value
        if presetsImportados != lista { presetsImportados = lista }
        if !fallos.isEmpty { aviso = "Hay presets importados que no se pueden leer: " + fallos.joined(separator: "; ") }
    }

    func dialogoImportarPresets() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.canChooseDirectories = true
        p.allowedContentTypes = ["xmp", "lrtemplate", "dng"].compactMap { UTType(filenameExtension: $0) } + [.jpeg, .tiff]
        p.prompt = "Importar"
        p.message = "Presets de Lightroom o Camera Raw (.xmp, .lrtemplate), de la foto o de una máscara; carpetas enteras, o fotos con sus ajustes dentro."
        guard p.runModal() == .OK else { return }
        let urls = p.urls
        Task { await importarPresets(urls) }
    }

    func importarPresets(_ urls: [URL]) async {
        guard let c = carpetaPresets else { return }
        var r = await Task.detached { c.importar(urls) }.value
        let m = guardarDeMascara(&r)
        await cargarPresetsImportados()
        aviso = Self.resumen(r, m)
    }

    /// Los que eran de una máscara, a la biblioteca (DT144). Los que no se pueden guardar van con los demás fallos.
    private func guardarDeMascara(_ r: inout CarpetaPresets.Informe) -> MascarasImportadas {
        var m = MascarasImportadas()
        guard let b = biblioteca, !r.deMascara.isEmpty else { return m }
        for x in r.deMascara {
            do {
                if try b.importarAjustesMascara(x.nombre, x.ajustes, carpeta: x.carpeta) {
                    m.nuevos.append(x.nombre)
                    m.carpetas.insert(x.carpeta)
                } else { m.yaEstaban += 1 }
            } catch { r.fallos.append("«\(x.nombre)»: \(frase(error))") }
        }
        recargarAjustesGuardados()
        return m
    }

    struct MascarasImportadas {
        var nuevos: [String] = [], yaEstaban = 0, carpetas: Set<String> = []

        /// Lo que entró, y dónde está.
        var frase: String? {
            guard !nuevos.isEmpty else { return nil }
            let que = nuevos.count == 1 ? "«\(nuevos[0])» es para una máscara: está" : "\(nuevos.count) son para máscaras: están"
            let donde = carpetas.count == 1 ? "en la carpeta «\(carpetas.first ?? "")»" : "en \(carpetas.count) carpetas"
            return "\(que) en Máscaras, en «Ajustes guardados», \(donde)."
        }
    }

    /// Lo que pasó al importar, en pocas líneas: cuántos, qué no se trajo (con los presets que lo llevaban) y qué falló.
    static func resumen(_ r: CarpetaPresets.Informe, _ m: MascarasImportadas = MascarasImportadas()) -> String {
        func cuantos(_ n: Int, _ uno: String, _ varios: String) -> String { n == 1 ? uno : "\(n) \(varios)" }
        var l: [String] = []
        if !r.nuevos.isEmpty { l.append(r.nuevos.count == 1 ? "Importado «\(r.nuevos[0])»." : "Importados \(r.nuevos.count) presets.") }
        if let f = m.frase { l.append(f) }
        let ya = r.yaEstaban.count + m.yaEstaban
        if ya > 0 { l.append(cuantos(ya, "Uno ya estaba.", "ya estaban.")) }
        if !r.perdido.isEmpty {
            var de: [String: [String]] = [:]
            for (nombre, cosas) in r.perdido { for c in cosas { de[c, default: []].append(nombre) } }
            let cosas = de.sorted { ($0.value.count, $1.key) > ($1.value.count, $0.key) }
                .map { "\($0.key) (\($0.value.count == 1 ? "«\($0.value[0])»" : "\($0.value.count) presets"))" }
            l.append("Esto no se ha traído: " + lista(cosas) + ".")
        }
        if !r.fallos.isEmpty { l.append("No se pudieron importar " + lista(r.fallos) + ".") }
        return l.isEmpty ? "No había nada que importar." : l.joined(separator: "\n\n")
    }

    /// Hasta ocho cosas; el resto, contado.
    private static func lista(_ x: [String]) -> String {
        x.count <= 8 ? x.joined(separator: "; ") : x.prefix(8).joined(separator: "; ") + " y \(x.count - 8) más"
    }

    /// Aplica un preset importado al 100 % en un paso de deshacer, como uno de fábrica.
    func aplicarPresetImportado(_ p: PresetLightroom) {
        guard let r = revelado, let s = seleccion else { return }
        do {
            let d = Documento.proceso2(try r.conAjustes(p.ajustes, cantidad: 100))
            confirmar(d, desde: documento, nombre: "Preset: \(p.nombre)")
            ofrecerCantidad(documento == d ? PresetAplicado(id: p.id, nombre: p.nombre, ajustes: p.ajustes, foto: s, cantidad: 100, antes: r, despues: d) : nil)
        } catch { aviso = "Preset «\(p.nombre)»: \(error)" }
    }

    /// Pregunta dónde y escribe un preset para Lightroom y Camera Raw. El nombre del fichero es el del preset.
    func dialogoExportarPreset(_ f: PresetEscrito.Fuente, nombre: String) {
        let p = NSSavePanel()
        p.allowedContentTypes = [UTType(filenameExtension: "xmp") ?? .xml]
        p.nameFieldStringValue = CarpetaPresets.nombreDeFichero(nombre) + ".xmp"
        p.nameFieldLabel = "Nombre:"
        p.prompt = "Exportar"
        p.message = "Un preset para Lightroom y Photoshop (Camera Raw). Allí se importa desde el panel de ajustes preestablecidos."
        guard p.runModal() == .OK, let u = p.url else { return }
        exportarPreset(f, a: u)
    }

    func exportarPreset(_ f: PresetEscrito.Fuente, a u: URL) {
        let nombre = u.deletingPathExtension().lastPathComponent
        do {
            let e = try PresetEscrito.de(f, nombre: nombre)
            try Data(e.xmp.utf8).write(to: u, options: .atomic)
            aviso = "Exportado «\(nombre)»." + (e.noCaben.isEmpty ? "" : "\n\nEsto no existe en Lightroom y no va en el preset: " + e.noCaben.joined(separator: "; ") + ".")
        } catch { aviso = "No se pudo exportar «\(nombre)»: \(error)" }
    }

    func ensenarPresetsImportados() {
        guard let c = carpetaPresets else { return }
        try? FileManager.default.createDirectory(at: c.url, withIntermediateDirectories: true)
        NSWorkspace.shared.open(c.url)
    }
}

/// Los importados, un menú por grupo, dentro de «Aplicar un preset».
struct MenuPresetsImportados: View {
    var m: Modelo
    var body: some View {
        if !m.presetsImportados.isEmpty {
            Divider()
            Section("De Lightroom y Camera Raw") {
                ForEach(m.gruposImportados, id: \.self) { g in
                    Menu(g) { ForEach(m.presetsImportados.filter { $0.grupo == g }) { p in Button(p.nombre) { m.aplicarPresetImportado(p) } } }
                }
            }
        }
    }
}

/// «Lightroom y Photoshop»: traer presets y llevarse los nuestros.
struct MenuLightroom: View {
    var m: Modelo
    var body: some View {
        Menu("Lightroom y Photoshop") {
            Button("Importar presets…") { m.dialogoImportarPresets() }
            Button("Exportar los ajustes de esta foto…") {
                if let r = m.revelado { m.dialogoExportarPreset(.revelado(r), nombre: m.fotoSeleccionada?.nombre ?? "Mi preset") }
            }
            .disabled(!m.esRevelado)
            if let l = Modelo.presets {
                Menu("Exportar un preset de CedarLabs") {
                    ForEach(l.grupos) { g in
                        Menu(g.nombre) { ForEach(l.de(g.id)) { p in Button(p.nombre + "…") { m.dialogoExportarPreset(.fabrica(p.id), nombre: p.nombre) } } }
                    }
                }
            }
            Divider()
            Button("Enseñar los importados en el Finder") { m.ensenarPresetsImportados() }
        }
        .help("Trae presets de Lightroom o Camera Raw (.xmp y .lrtemplate) y guarda los de aquí para usarlos allí. Siempre se dice qué no se ha podido llevar.")
    }
}
