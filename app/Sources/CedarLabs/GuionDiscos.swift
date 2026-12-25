import AppKit
import CedarKit

/// T101, D6: las que faltan, con un disco de verdad (una imagen montada). Sección `discos`.
extension Guion {
    private func orden(_ programa: String, _ a: [String]) async -> Bool {
        await Task.detached {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: programa)
            p.arguments = a
            p.standardOutput = FileHandle.nullDevice
            p.standardError = FileHandle.nullDevice
            do { try p.run() } catch { return false }
            p.waitUntilExit()
            return p.terminationStatus == 0
        }.value
    }

    func discosT101(_ m: Modelo) async {
        guard let origen = ficheros.first?.deletingLastPathComponent(), let base = try? Data(contentsOf: origen.appendingPathComponent("srgb_q90.jpg")) else { return exige(false, "discos: sin original") }
        let imagen = dir.appendingPathComponent("disco.dmg").path, fm = FileManager.default
        let uno = URL(fileURLWithPath: "/Volumes/CEDAR T101"), dos = URL(fileURLWithPath: "/Volumes/CEDAR T101 otro")
        guard !fm.fileExists(atPath: uno.path), !fm.fileExists(atPath: dos.path) else { return exige(false, "discos: ya hay un disco con ese nombre") }
        func monta() async -> Bool { await orden("/usr/bin/hdiutil", ["attach", imagen, "-noautoopen"]) }
        func quita(_ u: URL) async -> Bool { await orden("/usr/bin/hdiutil", ["detach", u.path, "-force"]) }
        guard await orden("/usr/bin/hdiutil", ["create", "-size", "20m", "-fs", "HFS+", "-volname", "CEDAR T101", imagen]), await monta() else { return exige(false, "discos: no se pudo montar la imagen") }
        await conCopias(m, []) { _ in
            let carpeta = uno.appendingPathComponent("2026"), urls = ["t101 a.jpg", "t101 b.jpg"].map { carpeta.appendingPathComponent($0) }
            do {
                try fm.createDirectory(at: carpeta, withIntermediateDirectories: true)
                for (k, u) in urls.enumerated() { try (base + Data("t101 \(k)".utf8)).write(to: u) }
            } catch { return exige(false, "discos: \(error)") }
            await m.importar(urls)
            let ids = urls.compactMap { u in m.fotos.first { $0.path == u.path }?.id }, otra = m.fotos.first { !ids.contains($0.id) }?.id
            guard ids.count == 2, let otra else { return exige(false, "discos: importadas \(ids.count) de 2") }
            await m.seleccionar(otra)  // con una del disco abierta, macOS no lo deja expulsar sin forzarlo

            // Al quitarlo y volver a ponerlo, sin salir de la app.
            exige(await quita(uno), "discos: no se puede quitar")
            exige(await esperar(tope: 5) { m.faltan == Set(ids) } != nil, "discos: al quitar el disco faltan \(m.faltan), y son \(ids)")
            let boton = "Buscarlos en los demás discos"
            exige(activaEnMenus(["Foto", boton]) == true, "discos: con dos que faltan, el menú no deja buscarlas")
            m.buscarEnLosDemasDiscos()
            exige(await esperar(tope: 10) { m.busqueda == nil && m.aviso != nil } != nil && m.ultimaBusqueda?.encontradas.isEmpty == true, "discos: sin el disco encontró \(String(describing: m.ultimaBusqueda))")
            exige(m.aviso?.hasPrefix("No están en su misma carpeta en «") == true && m.aviso?.contains("usa «Buscar…»") == true, "discos: sin el disco dice «\(m.aviso ?? "nada")»")
            await cerrarAviso(m)
            exige(await monta(), "discos: no se vuelve a montar")
            exige(await esperar(tope: 5) { m.faltan.isEmpty } != nil, "discos: con el disco de vuelta siguen faltando \(m.faltan)")

            // Con otro nombre, la misma ruta ya no está: se busca en los demás.
            exige(await orden("/usr/sbin/diskutil", ["rename", uno.path, dos.lastPathComponent]), "discos: no se puede cambiar el nombre")
            exige(await esperar(tope: 5) { m.faltan == Set(ids) } != nil, "discos: con otro nombre faltan \(m.faltan), y son \(ids)")
            let fechas = urls.map { u in try? fm.attributesOfItem(atPath: dos.appendingPathComponent("2026/\(u.lastPathComponent)").path)[.modificationDate] as? Date }
            m.espacio = .studio
            await finDeEvento("discos, Studio")
            await capturar("83_faltan_discos")
            exige(elegirEnMenus(["Foto", boton]), "discos: el menú no las busca")
            exige(await esperar(tope: 10) { m.busqueda == nil && m.aviso != nil } != nil, "discos: la búsqueda no acaba")
            exige(m.aviso == "Encontradas las 2 en los demás discos." && m.faltan.isEmpty, "discos: dice «\(m.aviso ?? "nada")», y faltan \(m.faltan)")
            await cerrarAviso(m)
            exige(ids.allSatisfy { id in m.fotos.first { $0.id == id }?.path.hasPrefix(dos.path + "/2026/") == true }, "discos: no están en el disco nuevo")
            exige(urls.map { u in try? fm.attributesOfItem(atPath: dos.appendingPathComponent("2026/\(u.lastPathComponent)").path)[.modificationDate] as? Date } == fechas, "discos: buscar tocó los ficheros")
            await m.seleccionar(ids[0])
            exige(await esperar(tope: 10) { m.hayFoto && m.seleccion == ids[0] } != nil && m.integridad == .intacto, "discos: la encontrada no se abre")
            exige(activaEnMenus(["Foto", boton]) == false, "discos: sin ninguna que falte, el menú sigue activo")
            await m.seleccionar(otra)
        }
        for u in [uno, dos] where fm.fileExists(atPath: u.path) { exige(await quita(u), "discos: \(u.lastPathComponent) se queda montado") }
        try? fm.removeItem(atPath: imagen)
        paso("discos_t101", [:])
    }
}
