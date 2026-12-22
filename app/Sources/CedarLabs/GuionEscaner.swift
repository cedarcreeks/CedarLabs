import AppKit
import CedarKit
import Combine
import Foundation
import CedarScanKit
import CedarScanUI

/// B2 de la beta (DT063): escanear con el Epson V100 desde la app, de punta a punta, con el escáner de verdad y una tira de
/// 35 mm de negativo color en el portanegativos (`scripts/escanear_de_punta_a_punta.sh`; no va en `verificar_app.sh`, que
/// corre sin escáner). Un carrete nuevo; «Escanear…» con ese carrete; en la ventana del escáner (la de CedarScan, por las
/// mismas llamadas que sus controles), película en bruto a 48 bits y 600 ppp, girada a la izquierda; vista previa; sólo el
/// fotograma 2. El fichero tiene que entrar en el carrete con el número 1 y su escaneo apuntado (§26.4); después se revela
/// como negativo color desde el menú del material (se mide) y se exporta a JPEG. Dos veces: con el driver de Epson y con el
/// propio (T044), cada una en su carrete; los dos ficheros los compara el guion de bash.
extension Guion {
    func escaneoB2(_ m: Modelo) async {
        await escaneoB2(m, propio: false)
        await escaneoB2(m, propio: true)
    }

    private func escaneoB2(_ m: Modelo, propio: Bool) async {
        let clave = propio ? "b2p" : "b2"
        let nombreCarrete = propio ? "Escaneo T044" : "Escaneo B2"
        var hechos: [String: Any] = [:]
        // El carrete, por su hoja.
        m.nuevoCarrete()
        m.hojaCarrete?.nombre = nombreCarrete
        m.hojaCarrete?.proceso = "C-41"
        guard let carrete = m.guardarHojaCarrete() else {
            exige(false, "no se creó el carrete del escaneo (\(m.hojaCarrete?.error ?? m.aviso ?? "-"))")
            return
        }
        m.carreteEscaneo = carrete.id
        // El escáner con una carpeta del guion y sus preferencias aparte, y su ventana.
        let carpeta = dir.appendingPathComponent("escaneos", isDirectory: true)
        // Sin lo que dejó elegido la corrida anterior: la ventana tiene que salir con el driver de Epson.
        if !propio { UserDefaults.standard.removeObject(forKey: "guion.v100.ownDriver") }
        let e = m.preparaEscaner(prefijo: "guion.v100.", carpeta: carpeta)
        e.folder = carpeta
        // Cada estado del escáner con su segundo: si algo lo cambia a mitad de una vista previa o un escaneo, queda dicho.
        let inicio = Date()
        var fases: [String] = []
        let sigue = e.$phase.sink { f in
            fases.append(String(format: "%.1f s \(f)", Date().timeIntervalSince(inicio)))
        }
        defer { sigue.cancel(); paso("\(clave)_fases", ["fases": fases]) }
        m.abrirEscaner()
        let ventana = await esperar(tope: 5) { NSApp.windows.contains { $0.title == "Escanear" && $0.isVisible } }
        exige(ventana != nil, "«Escanear…» no abrió la ventana del escáner")
        let listo = await esperar(tope: 30) { e.phase == .ready }
        exige(listo != nil, "el escáner no quedó listo en 30 s: \(e.phase) «\(e.message)»")
        guard listo != nil else { return }
        exige(e.offersOwnDriver, "la ventana no ofrece el driver propio")
        exige(propio || !e.usesOwnDriver, "la ventana no sale con el driver de Epson")
        if propio {
            await e.setOwnDriver(true)
            let cambiado = await esperar(tope: 30) { e.usesOwnDriver && e.phase == .ready } != nil
            exige(cambiado, "el driver propio no quedó listo: \(e.phase) «\(e.message)»")
            guard cambiado else { return }
        }
        hechos["escaner"] = e.scannerName
        exige(propio ? e.scannerName.contains("V100") : e.scanner.isV100, "el escáner no es un V100: \(e.scannerName)")
        exige(e.sources == Modelo.fuentesEscaner, "la ventana ofrece \(e.sources), no la película en bruto, la diapositiva y la cama")

        await e.setSource(.rawFilm)
        e.settings.imageType = .color48
        e.settings.resolution = 600
        e.settings.rotation = .left
        e.settings.prefix = "\(clave)_"
        e.settings.format = .tiff
        e.marginMM = 0
        exige(e.problem == nil, "ajustes del escaneo no válidos: \(e.problem ?? "")")
        let t0 = Date()
        await e.runPreview()
        hechos["vista_previa_s"] = Int(Date().timeIntervalSince(t0))
        let fotogramas = e.marquees.filter { !$0.manual }
        hechos["fotogramas"] = fotogramas.count
        exige(fotogramas.count >= 2, "la vista previa no encontró al menos 2 fotogramas (\(fotogramas.count)): «\(e.message)»")
        guard fotogramas.count >= 2 else { return }
        e.selectAll(false)
        e.toggle(fotogramas[1].id)
        // la ventana del escáner, no la principal (el 21-dic la captura salió de la principal)
        let ventanaEscaner = NSApp.windows.first { $0.title == "Escanear" && $0.isVisible }
        exige(ventanaEscaner != nil, "no está abierta la ventana «Escanear»")
        await capturar("\(clave)_ventana_escaner", ventana: ventanaEscaner)
        // En qué estado se pide el escaneo: el 21-dic, dos veces, el primero de una tanda no arrancó y no quedó dicho por qué.
        hechos["antes_de_escanear"] = "\(e.phase) «\(e.message)»; elegidos \(e.selectedCount) de \(e.marquees.count); unidad \(e.unit == nil ? "no" : "sí")"
        let t1 = Date()
        await e.runScan()
        hechos["escaneo_s"] = Int(Date().timeIntervalSince(t1))
        hechos["estado"] = e.message
        exige(e.lastFiles.count == 1, "el escaneo no dejó un fichero: \(e.lastFiles) «\(e.message)»")
        exige(e.message == "1 escaneada, en el carrete «\(nombreCarrete)»", "la barra del escáner dice «\(e.message)»")
        guard let fichero = e.lastFiles.first else { return }

        // En la biblioteca: el carrete, el número y el escaneo.
        let foto = m.fotos.first { $0.path == fichero.path }
        exige(foto != nil, "el escaneo no entró en la biblioteca (\(m.aviso ?? "-"))")
        guard let foto else { return }
        exige(foto.roll_id == carrete.id && foto.number == 1, "entró en el carrete \(foto.roll_id ?? -1) con el número \(foto.number ?? -1)")
        let o = foto.photo
        exige(o.scanner == (propio ? "\(e.scannerName) (driver de CedarScan)" : e.scannerName) && o.resolution_dpi == 600 && o.scan_mode == "negative_transparency"
              && (o.scanned_at ?? 0) > Int64(t1.timeIntervalSince1970) - 5 && o.bits == 16,
              "el escaneo apuntado no es el hecho: \(o.scanner ?? "-") \(o.resolution_dpi ?? -1) \(o.scan_mode ?? "-") \(o.scanned_at ?? -1) \(o.bits) bits")
        hechos["original"] = ["ancho": o.width, "alto": o.height, "bits": o.bits, "escaner": o.scanner ?? "-",
                              "ppp": o.resolution_dpi ?? -1, "modo": o.scan_mode ?? "-", "fichero": fichero.path]
        // Girado a la izquierda: el fotograma de 36 × 24 mm, tumbado.
        exige(o.width > o.height, "el fotograma girado no quedó apaisado: \(o.width)×\(o.height)")

        // Revelarlo como negativo color, desde su menú.
        NSApp.windows.first { $0.title == "Escanear" }?.orderOut(nil)
        await m.seleccionar(foto.id)
        m.espacio = .darkroom
        m.zoom(.ajustar)
        _ = await esperar { m.editada != nil }
        if m.revelado == nil { m.pasarARevelado02() }
        let material = await elegirEnMenu("Digital", "Negativo color (C-41)")
        let medido = await esperar { m.revelado?.material == "negative_colour" && !m.midiendo
            && m.revelado?.json().contains("\"measured\":{") == true } != nil
        exige(material && medido, "el escaneo no se reveló como negativo color medido (aviso: \(m.aviso ?? "-"))")
        await finDeEvento("material")
        await capturar("\(clave)_revelado")
        // Exportarlo.
        let salida = dir.appendingPathComponent("\(clave)_exportado.jpg")
        await m.exportar(formato: .jpeg(calidad: 90), a: salida)
        let exportado = FileManager.default.fileExists(atPath: salida.path)
        exige(exportado, "no se exportó el escaneo revelado (aviso: \(m.aviso ?? "-"))")
        if exportado, let s = CGImageSourceCreateWithURL(salida as CFURL, nil),
           let p = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any] {
            let w = p[kCGImagePropertyPixelWidth] as? Int ?? 0, h = p[kCGImagePropertyPixelHeight] as? Int ?? 0
            hechos["exportado"] = [w, h]
            exige(w == o.width && h == o.height, "el JPEG exportado mide \(w)×\(h) y el original \(o.width)×\(o.height)")
        }
        paso("\(clave)_escanear", hechos)
    }
}
