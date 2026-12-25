import AppKit
import CedarKit
import FujilinkKit
import FujilinkUI

/// La cámara (T059, DT087), en la primera pestaña (T066), contra una simulada y por las mismas llamadas que sus controles: los JPEG
/// entran en el carrete elegido, en orden e idénticos, también si a mitad se cambia de pestaña; un RAW y un vídeo, sólo en la carpeta;
/// a la cámara no se le manda nada fuera de la lista, y al dejarla se le dice adiós. La de verdad, sólo con la persona delante
/// (`docs/plan/FUJILINK_PRIMERA_PRUEBA.md`).
extension Guion {
    /// Las pestañas de la barra de herramientas, como las ve quien mira la ventana.
    private func pestanas() -> NSSegmentedControl? {
        // La barra de herramientas no cuelga del contenido de la ventana, sino de su marco.
        var pila = [ventanaApp?.contentView?.superview].compactMap(\.self)
        while let v = pila.popLast() {
            if let s = v as? NSSegmentedControl, (0..<s.segmentCount).contains(where: { s.label(forSegment: $0) == "Darkroom" }) { return s }
            pila.append(contentsOf: v.subviews)
        }
        return nil
    }

    private func pulsarPestana(_ nombre: String) -> Bool {
        guard let s = pestanas(), let i = (0..<s.segmentCount).first(where: { s.label(forSegment: $0) == nombre }) else { return false }
        s.selectedSegment = i
        return s.sendAction(s.action, to: s.target)
    }

    func camaraT059(_ m: Modelo) async {
        let nombres = pestanas().map { s in (0..<s.segmentCount).map { s.label(forSegment: $0) ?? "?" } } ?? []
        exige(nombres == ["Fujilink", "Studio", "Darkroom"], "las pestañas son \(nombres)")
        let antes = m.espacio
        defer { m.espacio = antes }
        // El número más bajo es la foto más nueva, como en la X-T30 II.
        var ficheros = Dictionary(uniqueKeysWithValues: SampleCard.files().map { ($0.key + 1, $0.value) })
        // La primera que se copia, del tamaño de una de verdad: tarda más en abrirse que las siguientes, y aun así entra la primera.
        ficheros[1] = .init(name: "DSCF8925.JPG", date: "20261222T190000", data: SampleCard.jpeg(6240, 4160, hue: 0.4),
                             thumbnail: SampleCard.jpeg(160, 120, hue: 0.4))
        // El RAF de la tarjeta de muestra es sólo la cáscara de uno; aquí, el de prueba, que se abre (T067).
        guard let junto = m.fotos.first(where: { $0.nombre == "srgb_q90.jpg" })?.path,
              let numeros = try? Data(contentsOf: URL(fileURLWithPath: junto).deletingLastPathComponent().appendingPathComponent("xtrans.raf"))
        else { return exige(false, "falta xtrans.raf junto a los originales del guion") }
        let deMuestra = ficheros
        for k in ficheros.keys where ficheros[k]?.name.hasSuffix(".RAF") == true { ficheros[k]?.data = [UInt8](numeros) }
        guard let c = SimulatedCamera(files: ficheros) else { return exige(false, "no arranca la cámara simulada") }
        defer { c.shutDown() }
        exige(m.camara.enlace == nil, "la cámara se preparó sin pedirla")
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
        // Por los tres caminos: el menú de archivo, su pestaña y el teclado de las pestañas (el mismo botón del menú).
        m.espacio = .studio
        exige(elegirEnMenus(["Archivo", "Fotos de la cámara…"]) && m.espacio == .fujilink, "«Archivo ▸ Fotos de la cámara…» no lleva a su pestaña: \(m.espacio)")
        m.espacio = .studio
        exige(await esperar(tope: 2) { self.pestanas()?.selectedSegment == 1 } != nil, "la barra no señala Studio")
        exige(pulsarPestana("Fujilink"), "la pestaña Fujilink no responde")
        exige(await esperar(tope: 2) { m.espacio == .fujilink } != nil, "la pestaña Fujilink lleva a \(m.espacio)")
        try? await Task.sleep(for: .milliseconds(400))  // sólo para la imagen
        await capturar("59_camara_guia")
        m.camara.carrete = carrete.id
        await v.connect()
        exige(await esperar(tope: 20) { v.phase == .ready && v.listed && v.rows.allSatisfy { $0.thumbnail != nil } } != nil,
              "la tarjeta no se listó: \(v.phase), \(v.rows.count) de \(ficheros.count), «\(v.problem ?? "-")»")
        exige(v.rows.count == ficheros.count, "se listan \(v.rows.count) de \(ficheros.count)")
        let fotos = v.rows.filter { $0.item?.name.hasSuffix(".JPG") == true }.prefix(4).map(\.id)
        let otros = v.rows.filter { $0.item?.name.hasSuffix(".JPG") == false }
        guard let raw = otros.first(where: { $0.item?.name.hasSuffix(".RAF") == true })?.id, let film = otros.first(where: { $0.item?.name.hasSuffix(".MOV") == true })?.id,
              fotos.count == 4 else { return exige(false, "la tarjeta no trae lo que se prueba") }
        let habia = m.fotos.count
        // A mitad se va a revelar: la copia sigue, y la barra de abajo lo dice.
        let copia = Task { await v.copy([fotos[0], fotos[1], raw, fotos[2], film, fotos[3]]) }
        exige(await esperar(tope: 10) { v.phase == .copying && v.copying.index >= 1 } != nil, "la copia no empezó")
        exige(pulsarPestana("Darkroom"), "la pestaña Darkroom no responde")
        await copia.value
        exige(await esperar(tope: 5) { m.espacio == .darkroom } != nil && v.phase == .ready, "al cambiar de pestaña: \(m.espacio), \(v.phase)")
        exige(await esperar(tope: 20) { m.camara.entradas == 5 } != nil, "entraron \(m.camara.entradas) de 5: \(m.camara.fallos)")
        let dentro = m.fotos(deCarrete: carrete.id)
        let copiadas = [fotos[0], fotos[1], raw, fotos[2], fotos[3]]
        exige(m.fotos.count == habia + 5 && dentro.map(\.nombre) == copiadas.compactMap { ficheros[$0]?.name },
              "en el carrete: \(dentro.map(\.nombre)); en la biblioteca, \(m.fotos.count - habia) más")
        exige(m.camara.enLaCarpeta == 1 && m.camara.fallos.isEmpty, "vídeo: \(m.camara.enLaCarpeta), fallos \(m.camara.fallos)")
        exige(zip(dentro, copiadas).allSatisfy { f, h in (try? Data(contentsOf: URL(fileURLWithPath: f.path))) == ficheros[h].map { Data($0.data) } },
              "una foto no es la de la cámara, byte a byte")
        exige(m.camara.resumen == "5 en la biblioteca · 1 sólo en la carpeta (vídeo)", "el resumen dice «\(m.camara.resumen)»")
        try? await Task.sleep(for: .milliseconds(400))  // sólo para la imagen
        await capturar("59c_camara_en_otra_pestana")
        m.espacio = .fujilink
        exige(await esperar(tope: 20) { v.rows.allSatisfy { $0.thumbnail != nil } } != nil, "al volver faltan miniaturas")
        try? await Task.sleep(for: .milliseconds(400))
        await capturar("59b_camara_copiadas")
        // Repetir no duplica nada: ya están.
        await v.copy(copiadas)
        await m.camara.cola?.value
        exige(m.fotos.count == habia + 5 && m.camara.entradas == 5, "copiar otra vez las duplicó")
        // Elegir una foto en la barra de la izquierda la enseña.
        m.elegirEnLaBarra(dentro.first?.id)
        exige(await esperar(tope: 5) { m.espacio == .darkroom && m.seleccion == dentro.first?.id } != nil, "la foto elegida en la barra no se ve: \(m.espacio)")
        // El RAF se revela desde los números del sensor, derecho, y no desde el JPEG que lleva dentro (T067).
        m.elegirEnLaBarra(dentro.count > 2 ? dentro[2].id : nil)
        exige(await esperar(tope: 10) { m.seleccion == dentro[2].id && !m.cargando && m.editada != nil } != nil, "el RAF no se abre: \(m.aviso ?? "-")")
        exige(m.info?.esRaw == true && m.info?.format == "RAF" && m.info?.width == 360 && m.info?.height == 240, "el RAF se lee como \(String(describing: m.info))")
        exige((m.editada?.height ?? 0) > (m.editada?.width ?? 0), "el RAF no sale derecho: \(m.editada?.width ?? 0) × \(m.editada?.height ?? 0)")
        try? await Task.sleep(for: .milliseconds(400))  // sólo para la imagen
        await capturar("67_raf")
        m.dejarLaCamara()  // lo que hace cerrar la ventana de la app
        exige(await esperar(tope: 10) { v.phase == .idle && c.politeEnds == 1 } != nil, "al dejarla no se despidió: \(v.phase), \(c.politeEnds)")
        exige(c.violations.isEmpty, "a la cámara le llegó algo que no debía: \(c.violations)")
        await dejarAMedias(m, v, deMuestra, raw)  // el de muestra pesa 6 MB: da tiempo a dejarlo a medias
        await miniaturasAlDia("camara_t059", m)
        paso("camara_t059", ["ordenes": c.orders.count, "carrete": dentro.map(\.nombre)])
    }

    /// Dejar la cámara con un RAW a medio copiar: se para, se dice adiós y no queda medio fichero.
    private func dejarAMedias(_ m: Modelo, _ v: LinkModel, _ ficheros: [UInt32: SimulatedCamera.File], _ raw: UInt32) async {
        var lenta = SimulatedCamera.Behaviour()
        lenta.pause = 0.15
        guard let c = SimulatedCamera(files: ficheros.filter { $0.key == raw }, behaviour: lenta) else { return exige(false, "no arranca la cámara lenta") }
        defer { c.shutDown() }
        v.settings.port = c.port
        let carpeta = dir.appendingPathComponent("camara_a_medias", isDirectory: true)
        v.folder = carpeta
        m.abrirCamara()
        await v.connect()
        exige(await esperar(tope: 20) { v.phase == .ready && v.listed } != nil, "la cámara lenta no se listó: \(v.phase), «\(v.problem ?? "-")»")
        let copia = Task { await v.copy([raw]) }
        exige(await esperar(tope: 10) { v.phase == .copying && v.copying.fraction > 0 } != nil && v.copying.fraction < 1, "no se llegó a mitad de la copia")
        m.dejarLaCamara()
        exige(await esperar(tope: 10) { v.phase == .idle && c.politeEnds == 1 } != nil,
              "dejarla a medias no se despidió: \(v.phase), \(c.politeEnds), va por \(v.copying.fraction)")
        await copia.value
        let quedan = (FileManager.default.enumerator(at: carpeta, includingPropertiesForKeys: [.isRegularFileKey])?.allObjects as? [URL] ?? [])
            .filter { (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true }
        exige(quedan.isEmpty && m.camara.enLaCarpeta == 1, "quedó algo a medias: \(quedan.map(\.lastPathComponent)), \(m.camara.enLaCarpeta)")
        exige(c.violations.isEmpty, "a la cámara lenta le llegó algo que no debía: \(c.violations)")
    }
}
