import AppKit
import CedarKit
import FujilinkKit
import FujilinkUI

/// La cámara (T059, DT087) contra una simulada, por las mismas llamadas que los controles de su ventana: los JPEG entran en el
/// carrete elegido, en orden e idénticos; un RAW y un vídeo, sólo en la carpeta; a la cámara no se le manda nada fuera de la
/// lista, y al cerrar la ventana se le dice adiós. La de verdad, sólo con la persona delante (`docs/plan/FUJILINK_PRIMERA_PRUEBA.md`).
extension Guion {
    func camaraT059(_ m: Modelo) async {
        if Modelo.sinCamara {
            // La versión de Releases: ni en los menús ni por la llamada, y nada preparado.
            exige(!elegirEnMenus(["Archivo", "Fotos de la cámara…"]), "la cámara sigue en «Archivo»")
            exige(!elegirEnMenus(["Ventana", "Fotos de la cámara"]) && !elegirEnMenus(["Window", "Fotos de la cámara"]), "la cámara sigue en «Ventana»")
            m.abrirCamara()
            try? await Task.sleep(for: .milliseconds(400))
            exige(m.camara.ventana == nil && !NSApp.windows.contains { $0.title == "Fotos de la cámara" && $0.isVisible }, "la cámara se abre")
            return paso("camara_t059", ["apagada": true])
        }
        var ficheros = SampleCard.files()
        // La primera que se copia, del tamaño de una de verdad: tarda más en abrirse que las siguientes, y aun así entra la primera.
        ficheros[25] = .init(name: "DSCF8925.JPG", date: "20261222T190000", data: SampleCard.jpeg(6240, 4160, hue: 0.4),
                             thumbnail: SampleCard.jpeg(160, 120, hue: 0.4))
        guard let c = SimulatedCamera(files: ficheros) else { return exige(false, "no arranca la cámara simulada") }
        defer { c.shutDown() }
        exige(m.camara.ventana == nil, "la cámara se preparó sin pedirla")
        m.nuevoCarrete()
        m.hojaCarrete?.nombre = "Cámara"
        guard let carrete = m.guardarHojaCarrete() else { return exige(false, "no se creó el carrete de la cámara") }
        let deFabrica = m.preparaCamara()
        exige(deFabrica.folder.path == Modelo.carpetaCamara.path || UserDefaults.standard.persistentDomain(forName: Bundle.main.bundleIdentifier ?? "")?["FujilinkFolder"] != nil,
              "copia a \(deFabrica.folder.path)")
        let v = deFabrica
        (v.keepsSettings, v.logFolder, v.simulated) = (false, nil, true)
        v.folder = dir.appendingPathComponent("camara", isDirectory: true)
        (v.settings.host, v.settings.port, v.settings.settle, v.settings.pollEvery) = ("127.0.0.1", c.port, 0.05, 0.05)
        exige(elegirEnMenus(["Archivo", "Fotos de la cámara…"]), "«Archivo ▸ Fotos de la cámara…» no está o está apagada")
        let suya = { NSApp.windows.first { $0.title == "Fotos de la cámara" && $0.isVisible } }
        exige(await esperar(tope: 5) { suya() != nil } != nil, "no se abrió la ventana de la cámara")
        try? await Task.sleep(for: .milliseconds(400))  // sólo para la imagen
        await capturar("59_camara_guia", ventana: suya())
        m.camara.carrete = carrete.id
        await v.connect()
        exige(await esperar(tope: 20) { v.phase == .ready && v.listed && v.rows.allSatisfy { $0.thumbnail != nil } } != nil,
              "la tarjeta no se listó: \(v.phase), \(v.rows.count) de \(v.total), «\(v.problem ?? "-")»")
        exige(v.rows.count == ficheros.count, "se listan \(v.rows.count) de \(ficheros.count)")
        let fotos = v.rows.filter { $0.item.name.hasSuffix(".JPG") }.prefix(4).map(\.id)
        let otros = v.rows.filter { !$0.item.name.hasSuffix(".JPG") }
        guard let raw = otros.first(where: { $0.item.name.hasSuffix(".RAF") })?.id, let film = otros.first(where: { $0.item.name.hasSuffix(".MOV") })?.id,
              fotos.count == 4 else { return exige(false, "la tarjeta no trae lo que se prueba") }
        let habia = m.fotos.count
        await v.copy([fotos[0], fotos[1], raw, fotos[2], film, fotos[3]])
        exige(await esperar(tope: 20) { m.camara.entradas == 4 } != nil, "entraron \(m.camara.entradas) de 4: \(m.camara.fallos)")
        let dentro = m.fotos(deCarrete: carrete.id)
        exige(m.fotos.count == habia + 4 && dentro.map(\.nombre) == fotos.compactMap { ficheros[$0]?.name },
              "en el carrete: \(dentro.map(\.nombre)); en la biblioteca, \(m.fotos.count - habia) más")
        exige(m.camara.enLaCarpeta == 2 && m.camara.fallos.isEmpty, "RAW y vídeo: \(m.camara.enLaCarpeta), fallos \(m.camara.fallos)")
        exige(zip(dentro, fotos).allSatisfy { f, h in (try? Data(contentsOf: URL(fileURLWithPath: f.path))) == ficheros[h].map { Data($0.data) } },
              "una foto no es la de la cámara, byte a byte")
        exige(m.camara.resumen == "4 en la biblioteca · 2 sólo en la carpeta (RAW o vídeo)", "el resumen dice «\(m.camara.resumen)»")
        await capturar("59b_camara_copiadas", ventana: suya())
        // Repetir no duplica nada: ya están.
        await v.copy(Array(fotos))
        await m.camara.cola?.value
        exige(m.fotos.count == habia + 4 && m.camara.entradas == 4, "copiar otra vez las duplicó")
        suya()?.close()
        exige(await esperar(tope: 10) { v.phase == .idle && c.politeEnds == 1 } != nil, "al cerrar la ventana no se despidió: \(v.phase), \(c.politeEnds)")
        exige(c.violations.isEmpty, "a la cámara le llegó algo que no debía: \(c.violations)")
        await cerrarAMedias(m, v, ficheros, raw, suya)
        await miniaturasAlDia("camara_t059", m)
        paso("camara_t059", ["ordenes": c.orders.count, "carrete": dentro.map(\.nombre)])
    }

    /// Cerrar la ventana con un RAW a medio copiar: se deja, se dice adiós y no queda medio fichero.
    private func cerrarAMedias(_ m: Modelo, _ v: LinkModel, _ ficheros: [UInt32: SimulatedCamera.File], _ raw: UInt32, _ ventana: () -> NSWindow?) async {
        var lenta = SimulatedCamera.Behaviour()
        lenta.pause = 0.15
        guard let c = SimulatedCamera(files: ficheros.filter { $0.key == raw }, behaviour: lenta) else { return exige(false, "no arranca la cámara lenta") }
        defer { c.shutDown() }
        v.settings.port = c.port
        let carpeta = dir.appendingPathComponent("camara_a_medias", isDirectory: true)
        v.folder = carpeta
        m.abrirCamara()
        exige(await esperar(tope: 5) { ventana() != nil } != nil, "la ventana no se volvió a abrir")
        await v.connect()
        exige(await esperar(tope: 20) { v.phase == .ready && v.listed } != nil, "la cámara lenta no se listó: \(v.phase), «\(v.problem ?? "-")»")
        let copia = Task { await v.copy([raw]) }
        exige(await esperar(tope: 10) { v.phase == .copying && v.copying.fraction > 0 } != nil && v.copying.fraction < 1, "no se llegó a mitad de la copia")
        ventana()?.close()
        exige(await esperar(tope: 10) { v.phase == .idle && c.politeEnds == 1 } != nil,
              "cerrar a medias no se despidió: \(v.phase), \(c.politeEnds), va por \(v.copying.fraction)")
        await copia.value
        let quedan = (FileManager.default.enumerator(at: carpeta, includingPropertiesForKeys: [.isRegularFileKey])?.allObjects as? [URL] ?? [])
            .filter { (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true }
        exige(quedan.isEmpty && m.camara.enLaCarpeta == 2, "quedó algo a medias: \(quedan.map(\.lastPathComponent)), \(m.camara.enLaCarpeta)")
        exige(c.violations.isEmpty, "a la cámara lenta le llegó algo que no debía: \(c.violations)")
    }
}
