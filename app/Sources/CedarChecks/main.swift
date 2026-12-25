// Comprobaciones de la capa Swift (DT001: sin XCTest con las Command Line Tools). Sale 1 si alguna falla y dice cuál.
// Uso: swift run CedarChecks   (desde app/, con el motor compilado: scripts/compilar_motor.sh)
import CedarKit
import CoreGraphics
import CryptoKit
import Foundation
import ImageIO
import PDFKit
import UniformTypeIdentifiers

nonisolated(unsafe) var fallos: [String] = []
nonisolated(unsafe) var hechas = 0
func exige(_ c: Bool, _ m: @autoclosure () -> String, linea: Int = #line) {
    hechas += 1
    if !c { fallos.append("línea \(linea): \(m())"); print("  FALLA \(m())") }
}
func seccion(_ s: String) { print("· \(s)") }

let raiz = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let fixtures = raiz.appendingPathComponent("engine/fixtures")
let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("cedarchecks-\(getpid())")
try! FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)   // se borra al final, antes del `exit`: un `defer` no corre

/// Decodifica con ImageIO a un búfer de 16 bits en el espacio de color del propio fichero (sin conversión).
func pixelesImageIO(_ url: URL) -> (CGImage, [UInt16])? {
    guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
          let img = CGImageSourceCreateImageAtIndex(src, 0, nil), let cs = img.colorSpace else { return nil }
    return (img, pixeles16(img, en: cs))
}

/// Escribe con ImageIO un TIFF de 16 bits en sRGB, de píxeles RGBX.
func escribirTiff16(_ px: [UInt16], _ w: Int, _ h: Int, en url: URL) throws {
    let datos = px.withUnsafeBufferPointer { Data(buffer: $0) }
    let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder16Little.rawValue)
    guard let prov = CGDataProvider(data: datos as CFData),
          let img = CGImage(width: w, height: h, bitsPerComponent: 16, bitsPerPixel: 64, bytesPerRow: w * 8,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info, provider: prov,
                            decode: nil, shouldInterpolate: false, intent: .defaultIntent),
          let dest = CGImageDestinationCreateWithURL(url as CFURL, "public.tiff" as CFString, 1, nil)
    else { throw CedarError(codigo: 99, mensaje: "no se pudo escribir el TIFF de prueba") }
    CGImageDestinationAddImage(dest, img, nil)
    exige(CGImageDestinationFinalize(dest), "ImageIO no escribió el TIFF de prueba")
}

/// Dibuja un CGImage en un contexto de 16 bits del espacio dado y devuelve las muestras (RGB sin X, o gris).
func pixeles16(_ img: CGImage, en cs: CGColorSpace) -> [UInt16] {
    let gris = cs.numberOfComponents == 1
    let comp = gris ? 1 : 4
    let ctx = CGContext(data: nil, width: img.width, height: img.height, bitsPerComponent: 16,
                        bytesPerRow: img.width * comp * 2, space: cs,
                        bitmapInfo: (gris ? CGImageAlphaInfo.none.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue)
                            | CGBitmapInfo.byteOrder16Little.rawValue)!
    ctx.interpolationQuality = .none
    ctx.draw(img, in: CGRect(x: 0, y: 0, width: img.width, height: img.height))
    let p = ctx.data!.bindMemory(to: UInt16.self, capacity: img.width * img.height * comp)
    var out: [UInt16] = []
    out.reserveCapacity(img.width * img.height * (gris ? 1 : 3))
    for i in 0..<(img.width * img.height) {
        if gris { out.append(p[i]) } else { out.append(p[i * 4]); out.append(p[i * 4 + 1]); out.append(p[i * 4 + 2]) }
    }
    return out
}

/// Los 256 grises de 8 bits en un espacio, gris o RGB.
func rampaGris(_ cs: CGColorSpace) -> CGImage {
    let comp = cs.numberOfComponents == 1 ? 1 : 4
    let datos = Data((0..<256).flatMap { v in (0..<comp).map { $0 == 3 ? 255 : UInt8(v) } })
    let info = CGBitmapInfo(rawValue: comp == 1 ? CGImageAlphaInfo.none.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue)
    return CGImage(width: 256, height: 1, bitsPerComponent: 8, bitsPerPixel: 8 * comp, bytesPerRow: 256 * comp, space: cs, bitmapInfo: info,
                   provider: CGDataProvider(data: datos as CFData)!, decode: nil, shouldInterpolate: false, intent: .defaultIntent)!
}

/// Muestras RGB de 16 bits de un espacio, en luz lineal (Rec.2020 lineal extendido) según ColorSync. Se le pasan en float:
/// con una imagen de 8 o 16 bits ColorSync convierte por tablas (medido el 15-dic: 111/1024 donde lo exacto es 0,10849),
/// y en float, exacto.
func lineal(_ muestras: [UInt16], ancho: Int, alto: Int, en origen: CGColorSpace) -> [Float] {
    var f: [Float] = []
    f.reserveCapacity(ancho * alto * 4)
    for i in 0..<(ancho * alto) {
        f.append(Float(muestras[i * 3]) / 65535); f.append(Float(muestras[i * 3 + 1]) / 65535)
        f.append(Float(muestras[i * 3 + 2]) / 65535); f.append(1)
    }
    let cs = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020)!
    let info = CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.floatComponents.rawValue
        | CGBitmapInfo.byteOrder32Little.rawValue
    let img = CGImage(width: ancho, height: alto, bitsPerComponent: 32, bitsPerPixel: 128, bytesPerRow: ancho * 16,
                      space: origen, bitmapInfo: CGBitmapInfo(rawValue: info),
                      provider: CGDataProvider(data: Data(bytes: f, count: f.count * 4) as CFData)!, decode: nil,
                      shouldInterpolate: false, intent: .defaultIntent)!
    let ctx = CGContext(data: nil, width: img.width, height: img.height, bitsPerComponent: 32,
                        bytesPerRow: img.width * 16, space: cs, bitmapInfo: info)!
    ctx.interpolationQuality = .none
    ctx.draw(img, in: CGRect(x: 0, y: 0, width: img.width, height: img.height))
    let p = ctx.data!.bindMemory(to: Float.self, capacity: img.width * img.height * 4)
    var out: [Float] = []
    out.reserveCapacity(img.width * img.height * 3)
    for i in 0..<(img.width * img.height) { out.append(p[i * 4]); out.append(p[i * 4 + 1]); out.append(p[i * 4 + 2]) }
    return out
}

func ejecutar() async {
    seccion("motor \(versionMotor)")

    seccion("abrir y la información de cada fichero de ImageIO")
    for (f, perfil, fuente) in [("p3_16.tif", "Display P3", "embedded"), ("adobe_8.tif", "Adobe RGB", "embedded"),
                                ("srgb_8.png", "sRGB", "declared-srgb"), ("gris_16.png", "Gray", "embedded"),
                                ("srgb_q90.jpg", "sRGB", "declared-srgb")] {
        do {
            let s = try SesionMotor(ruta: fixtures.appendingPathComponent(f).path)
            exige(s.info.width == 240 && s.info.height == 160, "\(f): \(s.info.width)×\(s.info.height)")
            exige(s.info.profile.contains(perfil), "\(f): perfil «\(s.info.profile)»")
            exige(s.info.color_source == fuente, "\(f): origen \(s.info.color_source)")
        } catch { exige(false, "\(f): \(error)") }
    }

    seccion("un RAW de cámara: se lee del sensor, se dice que es un RAW, no admite otro perfil y el diálogo lo deja elegir (T067)")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("xtrans.raf").path)
        exige(s.info.esRaw && s.info.format == "RAF" && !s.info.colorAsignado, "RAF: \(s.info)")
        exige(s.info.width == 360 && s.info.height == 240, "RAF: \(s.info.width)×\(s.info.height), y no el JPEG de 240×160 que lleva dentro")
        exige(s.info.origenColor == "De los números del sensor" && s.info.notes.contains { $0.contains("X-T30 II") }, "RAF: \(s.info.origenColor), \(s.info.notes)")
        for e in ["raf", "dng", "nef", "cr3", "arw"] {
            exige(UTType(filenameExtension: e)?.conforms(to: .rawImage) == true, "el diálogo de importar no deja elegir .\(e)")
        }
    } catch { exige(false, "RAF: \(error)") }

    seccion("diferencial contra ImageIO: el render neutro a 16 bits, dibujado en el espacio del fichero, da lo que lee ImageIO")
    for f in ["p3_16.tif", "adobe_8.tif", "srgb_8.png", "gris_16.png"] {
        let url = fixtures.appendingPathComponent(f)
        guard let (ref, refPx) = pixelesImageIO(url), let s = try? SesionMotor(ruta: url.path),
              let img = try? s.revelar(DocumentoEdicion.neutro, ladoMayor: 0, bits: 16) else { exige(false, "\(f): no se pudo preparar"); continue }
        exige(img.width == ref.width && img.height == ref.height, "\(f): tamaño")
        let nuestro = pixeles16(img, en: ref.colorSpace!)
        // Con perfil incrustado, el CGImage lleva el mismo perfil que lee ImageIO: exacto. Con sRGB declarado, el motor
        // etiqueta con su sRGB generado y ImageIO con el de Apple: ColorSync convierte entre dos sRGB que no son
        // idénticos byte a byte (medido el 15-dic: máximo 7/65535, 0,027 de un código de 8 bits). Un fallo de byte order o
        // de RGBX daría miles de códigos.
        let tolerancia = s.info.color_source == "embedded" ? 0 : 8
        let difs = zip(nuestro, refPx).map { abs(Int($0) - Int($1)) }
        let malas = difs.filter { $0 > tolerancia }.count
        exige(malas == 0, "\(f): \(malas) muestras a más de \(tolerancia)/65535 de ImageIO (máx \(difs.max() ?? 0))")
        exige(img.colorSpace?.copyICCData() as Data? == s.perfilICC, "\(f): el CGImage no lleva el perfil de la imagen")
    }

    seccion("la exposición cambia los píxeles de verdad (en Rust) y la vista reducida respeta el lado mayor")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        var doc = DocumentoEdicion.neutro
        let a = pixeles16(try s.revelar(doc, ladoMayor: 120), en: s.espacioColor)
        doc.exposicion = 1
        let bImg = try s.revelar(doc, ladoMayor: 120)
        let b = pixeles16(bImg, en: s.espacioColor)
        exige(max(bImg.width, bImg.height) <= 120, "lado mayor \(bImg.width)×\(bImg.height)")
        let suben = zip(a, b).filter { $1 > $0 }.count, bajan = zip(a, b).filter { $1 < $0 }.count
        exige(suben > a.count / 2 && bajan == 0, "+1 EV: suben \(suben), bajan \(bajan) de \(a.count)")
        doc.exposicion = 0
        doc.contraste = 60
        let c = pixeles16(try s.revelar(doc, ladoMayor: 120), en: s.espacioColor)
        exige(zip(a, c).contains { $0 != $1 }, "el contraste no cambió nada")
        let cont = s.contadores
        exige(cont.proxy == 1, "la vista reducida se calculó \(cont.proxy) veces (caché)")
    } catch { exige(false, "\(error)") }

    seccion("memoria entre Swift y Rust: cada búfer se libera al soltar su CGImage")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        let antes = ContadorBuferes.actuales
        do {
            var imgs: [CGImage] = []
            for i in 0..<20 {
                var d = DocumentoEdicion.neutro
                d.exposicion = Double(i) / 10
                imgs.append(try s.revelar(d, ladoMayor: 200))
            }
            exige(ContadorBuferes.actuales == antes + 20, "vivos con las imágenes: \(ContadorBuferes.actuales - antes)")
            _ = imgs.count
        }
        exige(ContadorBuferes.actuales == antes, "al soltarlas quedan \(ContadorBuferes.actuales - antes) búferes vivos")
    } catch { exige(false, "\(error)") }

    seccion("errores del motor con su tipo y su mensaje")
    do {
        _ = try SesionMotor(ruta: "/no/existe.tif")
        exige(false, "abrir un fichero que no existe no falló")
    } catch let e as CedarError {
        exige(e.tipo == .io && e.mensaje.contains("/no/existe.tif"), "\(e.tipo): \(e.mensaje)")
    } catch { exige(false, "\(error)") }
    do {
        _ = try normalizar(#"{"schema":1,"ops":[{"id":"x","kind":"exposure","params":{"ev":9},"version":1,"enabled":true}]}"#)
        exige(false, "una exposición de 9 EV pasó la validación")
    } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") } catch { exige(false, "\(error)") }
    exige((try? normalizar(DocumentoEdicion.neutro.json())) == DocumentoEdicion.neutro, "el neutro no va y vuelve igual")

    seccion("revelador: fuera del hilo principal, y la última petición gana")
    do {
        let s = try await Revelador.abrir(fixtures.appendingPathComponent("p3_16.tif").path)
        let r = Revelador(sesion: s)
        let resultados = await withTaskGroup(of: Int?.self) { g in
            for i in 0..<12 {
                g.addTask {
                    var d = DocumentoEdicion.neutro
                    d.exposicion = Double(i) / 4
                    return try? await r.revelar(d, ladoMayor: 0, bits: 16)?.generacion
                }
            }
            var v: [Int] = []
            for await x in g { if let x { v.append(x) } }
            return v
        }
        exige(resultados.count >= 1 && resultados.allSatisfy { $0 == 12 }, "entregadas \(resultados): sólo la generación 12")
    } catch { exige(false, "\(error)") }

    seccion("el borrador de un arrastre por la frontera (I13.6, F4): tamaño completo, 0,6 si pasa de largo, y nil al soltar")
    do {
        let e = EscalaArrastre()
        var escalas: [Float] = []
        for clave in UInt64(1)...10 {
            escalas.append(e.escala(foto: 3, control: "detail.nrColor", gpu: true, visto: clave - 1, ahora: 0) ?? -1)
            e.observar(clave: clave, ms: 56)
        }
        exige(escalas.first == 1 && escalas.last == 0.6 && !escalas.contains(-1), "escalas \(escalas)")
        exige(e.escala(foto: 3, control: nil, gpu: true, visto: nil, ahora: 1) == nil, "sin control hay arrastre")
        exige(e.escala(foto: 3, control: "detail.nrColor", gpu: false, visto: nil, ahora: 1) == 0.6, "sin la GPU, no 0,6")
        prepararGPU()
    }

    seccion("revelador: la vista pedida sale en el acto aunque el hilo principal siga ocupado (I13.6), y la última gana")
    do {
        let s = try await Revelador.abrir(fixtures.appendingPathComponent("p3_16.tif").path)
        let r = Revelador(sesion: s)
        var a = DocumentoEdicion.neutro, b = DocumentoEdicion.neutro
        a.exposicion = 0.5
        b.exposicion = 1
        // Si la vista esperase al hilo principal no llegaría nunca: aquí lo tiene parado un semáforo (abajo, `fin.wait()`).
        let vigia = Task.detached {
            try? await Task.sleep(for: .seconds(10))
            guard !Task.isCancelled else { return }
            print("  FALLA la vista pedida no llegó en 10 s: espera al hilo principal")
            print("CedarChecks: FALLA por tiempo")
            exit(1)
        }
        defer { vigia.cancel() }
        let t0 = DispatchTime.now().uptimeNanoseconds
        let pa = r.pedirVista(a, ladoMayor: 0, bits: 16), pb = r.pedirVista(b, ladoMayor: 0, bits: 16)
        // El hilo principal, ocupado 300 ms sin soltarse, como SwiftUI redibujando el inspector tras mover un deslizador.
        while DispatchTime.now().uptimeNanoseconds - t0 < 300_000_000 {}
        let ra = try await pa.value, rb = try await pb.value
        exige(ra == nil, "la primera, superada por la segunda, se entregó")
        if let rb {
            let ms = Double(rb.inicio - t0) / 1e6
            exige(ms < 150, "la vista empezó a los \(Int(ms)) ms de pedirla: esperó al hilo principal")
            let ref = try s.revelar(b, ladoMayor: 0, bits: 16)
            exige(pixeles16(rb.imagen, en: s.espacioColor) == pixeles16(ref, en: s.espacioColor), "la entregada no es la de la segunda")
        } else { exige(false, "la segunda no se entregó") }
    } catch { exige(false, "\(error)") }

    seccion("exportar: ImageIO lee el TIFF con el perfil de la imagen; el original no cambia; sobre el original, error")
    do {
        let origen = fixtures.appendingPathComponent("adobe_8.tif")
        let antes = try Data(contentsOf: origen)
        let s = try SesionMotor(ruta: origen.path)
        var d = DocumentoEdicion.neutro
        d.exposicion = 0.5
        let destino = tmp.appendingPathComponent("salida.tif")
        let rep = try s.exportar(d, a: destino.path, formato: .tiff16)
        exige(rep.source_unchanged && rep.bits == 16, "informe \(rep)")
        let src = CGImageSourceCreateWithURL(destino as CFURL, nil)
        let img = src.flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
        exige(img?.bitsPerComponent == 16, "ImageIO lee \(img?.bitsPerComponent ?? 0) bits")
        exige(img?.colorSpace?.copyICCData() as Data? == s.perfilICC, "el TIFF exportado no lleva el perfil de origen")
        let jpg = tmp.appendingPathComponent("salida.jpg")
        _ = try s.exportar(d, a: jpg.path, formato: .jpeg(calidad: 92))
        let j = CGImageSourceCreateWithURL(jpg as CFURL, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
        exige(j?.colorSpace?.copyICCData() as Data? == s.perfilICC, "el JPEG exportado no lleva el perfil de origen")
        do {
            _ = try s.exportar(d, a: origen.path, formato: .tiff8)
            exige(false, "exportar sobre el original no falló")
        } catch let e as CedarError { exige(e.tipo == .sobrescribiriaOriginal, "\(e.tipo)") }
        exige(try Data(contentsOf: origen) == antes, "el original cambió")
    } catch { exige(false, "\(error)") }

    seccion("biblioteca: añadir, guardar la edición, recuperarla, integridad")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("b.sqlite").path)
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("srgb_8.png").path)
        let f = try lib.anadir(s)
        var d = DocumentoEdicion.neutro
        d.contraste = -35
        try lib.guardar(d, foto: f.id)
        exige(try lib.edicion(foto: f.id) == d, "la edición no vuelve igual")
        exige(try lib.comprobar(foto: f.id) == .intacto, "integridad")
        exige(try lib.fotos().count == 1, "fotos")
    } catch { exige(false, "\(error)") }

    // Proceso 2 (I9, DT020–DT021): el revelado de Lightcraft detrás del motor.
    seccion("proceso 2, diferencial contra ColorSync: el revelado neutro, en Display P3, vuelve al original")
    // Tolerancia escrita antes de medir: 64/65535 por muestra (un cuarto de nivel de 8 bits). La cadena es nuestra entrada
    // (curva y matriz del perfil a Rec.2020 lineal), Lightcraft (a Display P3 en 16 bits) y ColorSync de vuelta al espacio
    // del fichero; una matriz o un blanco mal puestos darían miles. Adobe RGB no entra en la vista: tiene verdes fuera de
    // Display P3, y su prueba es la exportación, que sale en Adobe RGB. La referencia es lo que decodifica el motor (el
    // proceso 1 neutro, que para TIFF y PNG ya es idéntico a ImageIO, arriba): el JPEG lo decodifica distinto que ImageIO
    // (submuestreo de croma; medido el 15-dic, hasta 9.766/65535 en bordes duros, y el proceso 2 a 14 de lo nuestro), y
    // lo que se juzga aquí es el camino del color, no el decodificador.
    var perfilesVista = Set<Data>()
    for f in ["srgb_8.png", "p3_16.tif", "gris_16.png", "srgb_q90.jpg"] {
        let url = fixtures.appendingPathComponent(f)
        guard let (ref, _) = pixelesImageIO(url), let s = try? SesionMotor(ruta: url.path),
              let neutro = try? DocumentoRevelado.neutro(),
              let img = try? s.revelar(neutro, ladoMayor: 0, bits: 16),
              let p1 = try? s.revelar(DocumentoEdicion.neutro, ladoMayor: 0, bits: 16) else {
            exige(false, "\(f): no se pudo preparar"); continue
        }
        let refPx = pixeles16(p1, en: ref.colorSpace!)
        if let icc = img.colorSpace?.copyICCData() as Data? { perfilesVista.insert(icc) }
        let nuestro = pixeles16(img, en: ref.colorSpace!)
        let difs = zip(nuestro, refPx).map { abs(Int($0) - Int($1)) }
        let media = Double(difs.reduce(0, +)) / Double(max(difs.count, 1))
        print("    \(f): máx \(difs.max() ?? 0)/65535, media \(String(format: "%.2f", media))")
        exige((difs.max() ?? 0) <= 64, "\(f): hasta \(difs.max() ?? 0)/65535 de ColorSync (tolerancia 64)")
    }
    // La vista lleva siempre el mismo perfil (el Display P3 del motor), sea cual sea el del fichero.
    exige(perfilesVista.count == 1, "la vista del proceso 2 lleva \(perfilesVista.count) perfiles distintos")

    seccion("proceso 2: la vista por la GPU (I13.6, F2) cuenta en la sesión y es la de la CPU; sin encenderla, no se usa")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        var d = try DocumentoRevelado.neutro()
        d = try d.fijando("light.exposure", 0.8)
        let cpu = pixeles16(try s.revelar(d, ladoMayor: 200), en: s.espacioColor)
        exige(s.estadoGPU.gpu_renders == 0, "sin encenderla, la GPU hizo \(s.estadoGPU.gpu_renders) vistas")
        s.usarGPU(true)
        let gpu = pixeles16(try s.revelar(d, ladoMayor: 200), en: s.espacioColor)
        let e = s.estadoGPU
        exige(e.gpu_renders == 1 && e.gpu_fallback == nil, "la vista no fue por la GPU: \(e)")
        // 8 bits leídos a 16: un nivel de 8 bits son 257
        let max = zip(cpu, gpu).map { abs(Int($0) - Int($1)) }.max() ?? -1
        exige(cpu.count == gpu.count && max <= 3 * 257, "GPU frente a CPU: diferencia máxima \(max) (de 16 bits)")
    } catch { exige(false, "\(error)") }

    seccion("proceso 2: la exportación sale en el espacio del original y ColorSync la lee igual que el original")
    // Además de los 64/65535, una muestra vale si en luz lineal está a ≤ 4e-6 (unos 32 ulp de f32 en 1,0: el redondeo de
    // los dos productos de matriz, el nuestro y el de Lightcraft). Cerca de 0, una curva de potencia pura (Adobe RGB,
    // ProPhoto) tiene pendiente infinita y lo amplifica: medido el 15-dic, el magenta puro de Adobe RGB vuelve con un verde
    // de 136/65535, que son 1,25e-6 en lineal. El fallo que esta comprobación cazó ese día (la γ del perfil escrita como
    // `para` de tipo 0, que ColorSync lee con pendiente cerca del negro, DT021) daba 1,2e-3 en lineal: 300 veces el margen.
    for (f, espacio) in [("adobe_8.tif", "Adobe"), ("srgb_8.png", "sRGB"), ("p3_16.tif", "Display P3")] {
        let url = fixtures.appendingPathComponent(f)
        do {
            guard let (ref, refPx) = pixelesImageIO(url) else { exige(false, "\(f): ImageIO"); continue }
            let s = try SesionMotor(ruta: url.path)
            let dest = tmp.appendingPathComponent("p2-\(f).tif")
            let inf = try s.exportar(try DocumentoRevelado.neutro(), a: dest.path, formato: .tiff16)
            guard let (exp, _) = pixelesImageIO(dest) else { exige(false, "\(f): ImageIO no lee la exportación"); continue }
            exige(inf.profile?.contains(espacio) == true, "\(f): exportado en «\(inf.profile ?? "?")», no en \(espacio)")
            exige(exp.width == ref.width && exp.height == ref.height, "\(f): tamaño")
            let enOrigen = pixeles16(exp, en: ref.colorSpace!)
            let difs = zip(enOrigen, refPx).map { abs(Int($0) - Int($1)) }
            let (linExp, linRef) = (lineal(enOrigen, ancho: ref.width, alto: ref.height, en: ref.colorSpace!),
                                    lineal(refPx, ancho: ref.width, alto: ref.height, en: ref.colorSpace!))
            let fuera = difs.indices.filter { difs[$0] > 64 }
            let linMax = fuera.map { abs(linExp[$0] - linRef[$0]) }.max() ?? 0
            let malas = fuera.filter { abs(linExp[$0] - linRef[$0]) > 4e-6 }.count
            print("    \(f) → \(inf.profile ?? "?"): máx \(difs.max() ?? 0)/65535; \(fuera.count) muestras por encima de 64, a \(String(format: "%.2e", linMax)) en lineal como mucho")
            exige(malas == 0, "\(f): \(malas) muestras a más de 64/65535 y de 4e-6 en lineal del original (peor, \(String(format: "%.2e", linMax)))")
        } catch { exige(false, "\(f): \(error)") }
    }

    seccion("proceso 2: los controles por su id mueven el motor; fuera de rango, error; la biblioteca guarda los dos esquemas")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("srgb_8.png").path)
        let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
        let neutro = try DocumentoRevelado.neutro()
        let mas = try neutro.fijando("light.exposure", 1)
        exige(try mas.valor("light.exposure") == 1, "el control no guarda su valor")
        let a = pixeles16(try s.revelar(neutro, ladoMayor: 120), en: p3)
        let b = pixeles16(try s.revelar(mas, ladoMayor: 120), en: p3)
        let suma = { (v: [UInt16]) in v.reduce(0) { $0 + Int($1) } }
        exige(suma(b) > suma(a) * 11 / 10, "+1 EV no aclara la imagen (\(suma(a)) → \(suma(b)))")
        let controles = try ControlRevelado.todos()
        exige(controles.contains { $0.id == "light.exposure" && $0.section == "light" }, "la lista de controles")
        // Cada control, en el material en que vale: la conversión, en los dos negativos; su temperatura, tinte y
        // saturación, sólo en el negativo color (B1: el positivo de un B/N es gris).
        let bn = try neutro.conMaterial("negative_bw")
        let nc = try neutro.conMaterial("negative_colour")
        exige(bn.material == "negative_bw" && nc.material == "negative_colour" && neutro.material == "digital",
              "el material del documento")
        var porMaterial: [String: Int] = [:]
        for c in controles where c.min < c.max {
            porMaterial[c.material ?? "todos", default: 0] += 1
            let vale = { (d: DocumentoRevelado) in (try? d.fijando(c.id, c.max)) != nil }
            let (enDigital, enBN, enColor) = (vale(neutro), vale(bn), vale(nc))
            switch c.material {
            case nil: exige(enDigital && enBN && enColor, "\(c.id): su máximo \(c.max) no se acepta")
            case "negative": exige(!enDigital && enBN && enColor, "\(c.id): en los negativos (digital \(enDigital), B/N \(enBN), color \(enColor))")
            case "negative_colour": exige(!enDigital && !enBN && enColor, "\(c.id): sólo en el negativo color (B/N \(enBN), color \(enColor))")
            default: exige(false, "\(c.id): material «\(c.material!)»")
            }
        }
        exige(porMaterial["negative", default: 0] > 0 && porMaterial["negative_colour", default: 0] > 0,
              "ningún control de la conversión: \(porMaterial)")
        do {
            _ = try neutro.conMaterial("negative_color")
            exige(false, "un material desconocido pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        do {
            _ = try neutro.fijando("light.exposure", 99)
            exige(false, "+99 EV pasó la validación")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("p2.sqlite").path)
        let f = try lib.anadir(s)
        try lib.guardar(mas, foto: f.id)
        exige(try lib.documento(foto: f.id) == .proceso2(mas), "el revelado no vuelve igual de la biblioteca")
        do {
            _ = try lib.edicion(foto: f.id)
            exige(false, "leer como proceso 1 un revelado del proceso 2 no falló")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        let h = try s.histograma(mas)
        exige(h.pixels > 0, "histograma del proceso 2")
    } catch { exige(false, "\(error)") }

    seccion("negativo B/N (I10): medir y revelar por la frontera; sale gris y con tonos; un digital no se mide")
    do {
        // gris_16.png hace de escaneo de un negativo: lo que se comprueba es el camino (medir, guardar, revelar), no la
        // inversión, que juzga la respuesta conocida del motor (engine/crates/cedar-develop/tests/negativo_bn.rs).
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("gris_16.png").path)
        let neutro = try DocumentoRevelado.neutro()
        let medido = try s.medirNegativo(try neutro.conMaterial("negative_bw"))
        exige(medido.material == "negative_bw", "el documento medido sigue siendo un negativo B/N")
        exige(medido.json().contains("\"measured\":{"), "la medida no está en el documento")
        let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
        let px = pixeles16(try s.revelar(medido, ladoMayor: 96, bits: 16), en: p3)
        let trios = stride(from: 0, to: px.count - 2, by: 3).map { (px[$0], px[$0 + 1], px[$0 + 2]) }   // RGB, sin la X
        // Gris exacto en el búfer del motor (lo comprueba el test del puente); aquí, leído a través de ColorSync, con la
        // tolerancia de las secciones de arriba (64/65535).
        let separacion = trios.map { Int(max($0.0, $0.1, $0.2)) - Int(min($0.0, $0.1, $0.2)) }.max() ?? 0
        print("    negativo B/N: canales separados \(separacion)/65535 como mucho")
        exige(separacion <= 64, "el revelado de un negativo B/N no es gris: canales hasta \(separacion)/65535 aparte")
        exige((trios.map { $0.0 }.max() ?? 0) - (trios.map { $0.0 }.min() ?? 0) > 20_000, "el revelado no tiene tonos")
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("neg.sqlite").path)
        let f = try lib.anadir(s)
        try lib.guardar(medido, foto: f.id)
        exige(try lib.documento(foto: f.id) == .proceso2(medido), "el negativo medido no vuelve igual de la biblioteca")
        do {
            _ = try s.medirNegativo(neutro)
            exige(false, "medir un documento digital no falló")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "\(error)") }

    seccion("negativo (T041): la medida es de lo que hay dentro del recorte, y avisa si cogió el portanegativos")
    do {
        // Un negativo sintético con una banda opaca a la izquierda (el 25 %). La respuesta conocida la juzga el motor
        // (engine/crates/cedar-develop/tests/medida_en_el_recorte.rs); aquí, el camino: recortar y volver a medir.
        let (w, h) = (160, 100)
        var px = [UInt16](repeating: 65535, count: w * h * 4)
        for y in 0..<h {
            for x in 0..<w {
                let v = x < 40 ? 10.0 : 52000 - 36000 * Double(x - 40) / 119
                for c in 0..<3 { px[(y * w + x) * 4 + c] = UInt16(v * [1, 0.72, 0.48][c]) }
            }
        }
        let url = tmp.appendingPathComponent("portanegativos.tif")
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        let entero = try s.medirNegativo(try DocumentoRevelado.neutro().conMaterial("negative_colour"))
        exige(entero.eleccionesNegativo?.opaco == true, "con el portanegativos dentro no avisa")
        let recortado = try entero.recortando("crop.set", #"{"rect": [0.27, 0.0, 1.0, 1.0]}"#, ancho: w, alto: h)
        exige(recortado.eleccionesNegativo?.opaco == true, "recortar sin volver a medir no cambia la medida")
        let medido = try s.medirNegativo(recortado)
        exige(medido.eleccionesNegativo?.opaco == false, "recortado a la película y vuelto a medir, sigue avisando")
        exige(medido != recortado, "volver a medir con el recorte no cambió la medida")
    } catch { exige(false, "\(error)") }

    seccion("diapositiva (I11, R5): medir el velo en la montura y el mapa de lo no capturado, por la frontera")
    do {
        // Una diapositiva sintética escrita con ImageIO: montura de 0,003 lineal (10 % de cada lado), una rampa dentro y una
        // mancha de 10 × 10 en el máximo del original. Lo que se juzga es el camino; la respuesta conocida del mapa y del
        // velo la juzga el motor (engine/crates/cedar-develop/tests/diapositiva.rs).
        let (w, h) = (120, 80)
        let srgb = { (x: Double) -> Double in x <= 0.0031308 ? 12.92 * x : 1.055 * pow(x, 1 / 2.4) - 0.055 }
        var px = [UInt16](repeating: 0, count: w * h * 4)
        for y in 0..<h {
            for x in 0..<w {
                let dentro = (12..<108).contains(x) && (8..<72).contains(y)
                let mancha = (50..<60).contains(x) && (30..<40).contains(y)
                let v: UInt16 = !dentro ? UInt16((srgb(0.003) * 65535).rounded())
                    : mancha ? 65535 : UInt16((srgb(0.02 + 0.6 * Double(x) / Double(w)) * 65535).rounded())
                let i = (y * w + x) * 4
                (px[i], px[i + 1], px[i + 2], px[i + 3]) = (v, v, v, 65535)
            }
        }
        let url = tmp.appendingPathComponent("diapositiva.tif")
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        let diapo = try DocumentoRevelado.neutro().conMaterial("positive_colour")
        exige(diapo.material == "positive_colour", "el material de la diapositiva")
        let medido = try s.medirVelo(diapo)
        let j = try JSONSerialization.jsonObject(with: Data(medido.json().utf8)) as? [String: Any]
        let negro = ((j?["interpretation"] as? [String: Any])?["slide"] as? [String: Any])?["black"] as? [Double] ?? []
        print("    diapositiva: negro medido \(negro.map { String(format: "%.5f", $0) })")
        exige(negro.count == 3 && negro.allSatisfy { abs($0 - 0.003) < 2e-4 }, "el negro de la montura (0,003): \(negro)")
        // Los códigos de Swift son los del motor.
        exige(MapaCaptura.Codigo.allCases.map { Int($0.rawValue) } == MapaCaptura.codigosDeLaFrontera,
              "los códigos del mapa no son los de la frontera: \(MapaCaptura.codigosDeLaFrontera)")
        // El recorte del original: exactamente la mancha, con cualquier exposición.
        for ev in [0.0, -2.0] {
            let m = try s.mapaCaptura(try medido.fijando("light.exposure", ev), ladoMayor: 0)
            exige(m.ancho == w && m.alto == h, "tamaño del mapa \(m.ancho)×\(m.alto)")
            var enMancha = 0
            for y in 30..<40 { for x in 50..<60 where m.codigo(x: x, y: y) == .originalAlto { enMancha += 1 } }
            exige(enMancha == 100 && m.cuenta(.originalAlto) == 100,
                  "exposición \(ev): la mancha marcada \(enMancha) de 100, en total \(m.cuenta(.originalAlto))")
            exige(m.cuentas.reduce(0, +) == w * h, "el recuento no suma la imagen: \(m.cuentas)")
        }
        // El recorte del revelado: aparece al subir y se va al volver. Con los blancos: desde el proceso 28 la exposición sola
        // comprime sin llegar al blanco (T094).
        let subido = try s.mapaCaptura(try medido.fijando("light.exposure", 3).fijando("light.whites", 100), ladoMayor: 0)
        let neutroMapa = try s.mapaCaptura(medido, ladoMayor: 0)
        print("    diapositiva: recortado por el revelado con +3 EV y los blancos a 100 \(subido.cuenta(.reveladoAlto)), en neutro \(neutroMapa.cuenta(.reveladoAlto))")
        exige(subido.cuenta(.reveladoAlto) > 1000 && neutroMapa.cuenta(.reveladoAlto) == 0, "el recorte del revelado")
        // Con un giro, el mapa sale desde G5 (I13.5): sus cuentas suman el mapa y lo del original sigue marcado; medir un
        // digital, un error que lo dice.
        let girado = try s.mapaCaptura(try medido.fijando("geometry.rotate", 5), ladoMayor: 0)
        exige(girado.cuentas.reduce(0, +) == girado.ancho * girado.alto && girado.codigos.count == girado.ancho * girado.alto,
              "el mapa girado no cuadra: \(girado.cuentas)")
        exige(girado.cuenta(.originalAlto) > 0 || neutroMapa.cuenta(.originalAlto) == 0,
              "girado, lo del original desaparece: \(girado.cuentas) frente a \(neutroMapa.cuentas)")
        do {
            _ = try s.medirVelo(try DocumentoRevelado.neutro())
            exige(false, "medir el velo de un digital no falló")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "\(error)") }

    seccion("metadatos al exportar (I12, M1, M2 y M5): lo que ImageIO lee en el original lo lee en la exportación, y nada que mienta")
    // Criterios M1 y M2 de docs/TESTING.md, escritos antes del código. ImageIO escribe los originales y lee las exportaciones.
    do {
        /// Un campo: dónde está en las propiedades de ImageIO, y cómo se compara.
        enum Cmp { case texto, relativo, gps, ppp }
        typealias Campo = (nombre: String, dic: CFString?, clave: CFString, cmp: Cmp)
        let T = kCGImagePropertyTIFFDictionary, E = kCGImagePropertyExifDictionary, G = kCGImagePropertyGPSDictionary
        let I = kCGImagePropertyIPTCDictionary
        let comunes: [Campo] = [
            ("marca", T, kCGImagePropertyTIFFMake, .texto), ("modelo", T, kCGImagePropertyTIFFModel, .texto),
            ("autor", T, kCGImagePropertyTIFFArtist, .texto), ("copyright", T, kCGImagePropertyTIFFCopyright, .texto),
            ("descripción", T, kCGImagePropertyTIFFImageDescription, .texto),
            ("resolución x", nil, kCGImagePropertyDPIWidth, .ppp), ("resolución y", nil, kCGImagePropertyDPIHeight, .ppp),
        ]
        let campos: [String: [Campo]] = [
            "meta_escaner.tif": comunes + [("fecha", T, kCGImagePropertyTIFFDateTime, .texto)],
            "meta_camara.jpg": comunes + [
                ("fecha original", E, kCGImagePropertyExifDateTimeOriginal, .texto),
                ("exposición", E, kCGImagePropertyExifExposureTime, .relativo),
                ("diafragma", E, kCGImagePropertyExifFNumber, .relativo),
                ("ISO", E, kCGImagePropertyExifISOSpeedRatings, .texto),
                ("focal", E, kCGImagePropertyExifFocalLength, .relativo),
                ("objetivo", E, kCGImagePropertyExifLensModel, .texto),
                ("latitud", G, kCGImagePropertyGPSLatitude, .gps), ("ref. latitud", G, kCGImagePropertyGPSLatitudeRef, .texto),
                ("longitud", G, kCGImagePropertyGPSLongitude, .gps), ("ref. longitud", G, kCGImagePropertyGPSLongitudeRef, .texto),
                ("título", I, kCGImagePropertyIPTCObjectName, .texto), ("palabras clave", I, kCGImagePropertyIPTCKeywords, .texto),
            ],
        ]
        /// El valor de un campo como lo da ImageIO: de sus propiedades o, si no está, de su equivalente en el XMP.
        func valor(_ url: URL, _ c: Campo) -> Any? {
            guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
                  let p = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] else { return nil }
            if let d = c.dic {
                if let v = (p[d] as? [CFString: Any])?[c.clave] { return v }
                if let m = CGImageSourceCopyMetadataAtIndex(src, 0, nil),
                   let t = CGImageMetadataCopyTagMatchingImageProperty(m, d, c.clave) {
                    let v = CGImageMetadataTagCopyValue(t)
                    if let a = v as? [CGImageMetadataTag] { return a.compactMap { CGImageMetadataTagCopyValue($0) as? String } }
                    return v
                }
                return nil
            }
            return p[c.clave]
        }
        func texto(_ v: Any?) -> String? {
            switch v {
            case let a as [Any]: return a.map { "\($0)" }.joined(separator: "|")
            case let x?: return "\(x)"
            default: return nil
            }
        }
        func numero(_ v: Any?) -> Double? { (v as? NSNumber)?.doubleValue ?? (v as? String).flatMap(Double.init) }
        func iguales(_ a: Any?, _ b: Any?, _ cmp: Cmp) -> Bool {
            switch cmp {
            case .texto: return texto(a) != nil && texto(a) == texto(b)
            case .relativo, .gps, .ppp:
                guard let x = numero(a), let y = numero(b) else { return false }
                let tol = cmp == .relativo ? 1e-6 * abs(x) : (cmp == .gps ? 1e-6 : 0.01)
                return abs(x - y) <= tol
            }
        }
        /// Cuántas imágenes lleva el fichero además de la principal. En un JPEG, cada SOI (`FF D8 FF`) es una imagen (en los
        /// datos comprimidos un `FF` va seguido de `00` o de un RST, nunca de `D8`); en un TIFF, cada IFD de la cadena.
        /// `CGImageSourceCreateThumbnailAtIndex` no sirve: con las dos opciones en `false` devuelve imagen también sin miniatura
        /// (medido con las exportaciones de 349edb0).
        func miniaturas(_ url: URL) -> Int {
            guard let b = try? Data(contentsOf: url) else { return -1 }
            if b.starts(with: [0xFF, 0xD8]) {
                return (0..<(b.count - 2)).filter { b[$0] == 0xFF && b[$0 + 1] == 0xD8 && b[$0 + 2] == 0xFF }.count - 1
            }
            guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return -1 }
            return CGImageSourceGetCount(src) - 1
        }
        // El detector, con un caso que debe ver: un JPEG con miniatura escrito por ImageIO. Tiene que ser grande: con 240×160,
        // ImageIO no la incrusta aunque se le pida (medido).
        do {
            let conMini = tmp.appendingPathComponent("con-miniatura.jpg")
            let ctx = CGContext(data: nil, width: 1600, height: 1200, bitsPerComponent: 8, bytesPerRow: 0,
                                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            ctx.setFillColor(CGColor(red: 0.3, green: 0.5, blue: 0.7, alpha: 1))
            ctx.fill(CGRect(x: 0, y: 0, width: 1600, height: 1200))
            let d = CGImageDestinationCreateWithURL(conMini as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
            CGImageDestinationAddImage(d, ctx.makeImage()!, [kCGImageDestinationEmbedThumbnail: true] as CFDictionary)
            exige(CGImageDestinationFinalize(d) && miniaturas(conMini) == 1, "el detector de miniaturas no ve la de ImageIO")
        }
        /// M2 sobre una exportación: nada que contradiga los píxeles, el tamaño o el perfil.
        func noMiente(_ url: URL, _ que: String, ancho: Int, alto: Int, srgb: Bool) {
            guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
                  let p = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] else {
                exige(false, "M2 \(que): ImageIO no la lee"); return
            }
            let tiff = p[T] as? [CFString: Any] ?? [:], exif = p[E] as? [CFString: Any] ?? [:]
            for o in [p[kCGImagePropertyOrientation], tiff[kCGImagePropertyTIFFOrientation]] {
                exige(o == nil || numero(o) == 1, "M2 \(que): orientación \(o!) (los píxeles ya salen como se ven)")
            }
            if let cs = exif[kCGImagePropertyExifColorSpace] {
                exige(numero(cs) != 1 || srgb, "M2 \(que): el EXIF dice sRGB y el perfil no lo es")
            }
            for (k, n) in [(kCGImagePropertyExifPixelXDimension, ancho), (kCGImagePropertyExifPixelYDimension, alto)] {
                if let v = exif[k] { exige(numero(v) == Double(n), "M2 \(que): \(k) = \(v), exportada de \(n)") }
            }
            exige(miniaturas(url) == 0, "M2 \(que): lleva \(miniaturas(url)) miniaturas")
            if let m = CGImageSourceCopyMetadataAtIndex(src, 0, nil), let tags = CGImageMetadataCopyTags(m) as? [CGImageMetadataTag] {
                for t in tags {
                    let n = "\(CGImageMetadataTagCopyPrefix(t) as String? ?? "?"):\(CGImageMetadataTagCopyName(t) as String? ?? "?")"
                    exige(!n.hasPrefix("crs:") && n != "photoshop:ICCProfile", "M2 \(que): el XMP lleva \(n)")
                }
            }
        }
        let neutro = try DocumentoRevelado.neutro()
        // M5: lo que el informe dice que se conservó, con los nombres de Lightcraft (de lo que escribe generar_fixtures.swift).
        let m5: [String: [String]] = [
            "meta_escaner.tif": ["make", "model", "capture_time", "artist", "copyright", "caption", "resolution"],
            "meta_camara.jpg": [
                "make", "model", "lens_model", "capture_time", "exposure_time", "f_number", "iso", "focal_length", "gps",
                "artist", "copyright", "title", "caption", "keywords", "resolution",
            ],
        ]
        for f in ["meta_escaner.tif", "meta_camara.jpg"] {
            let url = fixtures.appendingPathComponent(f)
            let s = try SesionMotor(ruta: url.path)
            var casos: [(String, any DocumentoMotor, FormatoExportacion, EspacioColor?)] = [
                ("tiff8", neutro, .tiff8, nil), ("tiff16", neutro, .tiff16, nil), ("jpeg", neutro, .jpeg(calidad: 90), nil),
                ("tiff16 → ProPhoto", neutro, .tiff16, .proPhoto),
            ]
            if f == "meta_camara.jpg" { casos.append(("tiff16, proceso 1", DocumentoEdicion.neutro, .tiff16, nil)) }
            for (n, doc, formato, espacio) in casos {
                let ext = if case .jpeg = formato { "jpg" } else { "tif" }
                let dest = tmp.appendingPathComponent("m-\(f)-\(n.filter(\.isLetter)).\(ext)")
                let inf = try s.exportar(doc, a: dest.path, formato: formato, espacio: espacio)
                var malos: [String] = []
                for c in campos[f]! where !iguales(valor(url, c), valor(dest, c), c.cmp) {
                    malos.append("\(c.nombre) (\(texto(valor(url, c)) ?? "—") → \(texto(valor(dest, c)) ?? "—"))")
                }
                print("    M1 \(f) en \(n): \(campos[f]!.count - malos.count) de \(campos[f]!.count) campos")
                exige(malos.isEmpty, "M1 \(f) en \(n): no se conservan \(malos.joined(separator: ", "))")
                noMiente(dest, "\(f) en \(n)", ancho: inf.width, alto: inf.height, srgb: espacio == nil)
                exige(inf.metadata == m5[f]!, "M5 \(f) en \(n): el informe dice \(inf.metadata ?? [])")
                exige(inf.metadata_notes == [], "M5 \(f) en \(n): notas \(inf.metadata_notes ?? [])")
            }
        }
    } catch { exige(false, "\(error)") }

    seccion("gestión de color (I12, A6): convertir conserva lo que se ve y asignar cambia lo que significan, contra ColorSync")
    // Criterios C1 y S3b de docs/TESTING.md. La tolerancia es la de A6 en I9: 64/65535 por muestra, o ≤ 4e-6 en luz lineal
    // (Rec.2020 extendido según ColorSync) para las que pasen de 64. En S3b la lineal suma dos pasos de 2⁻¹⁶ por unidad de
    // suma del píxel: motor y ColorSync leen con matrices distintas (la exacta y la del perfil redondeado; medido).
    do {
        let espacios = try EspacioColor.delMotor()
        exige(espacios.map(\.id) == EspacioColor.allCases.map(\.rawValue), "los espacios de Swift no son los del motor: \(espacios)")
        let nombre = Dictionary(uniqueKeysWithValues: espacios.map { ($0.id, $0.nombre) })
        let neutro = try DocumentoRevelado.neutro()
        /// Cuántas muestras de los píxeles `cuentan` pasan de la tolerancia, la peor en códigos y la peor en lineal.
        func comparar(_ a: [UInt16], _ b: [UInt16], ancho: Int, alto: Int, en cs: CGColorSpace,
                      pasosMatriz: Float = 0, cuentan: (Int) -> Bool = { _ in true }) -> (malas: Int, max: Int, lin: Float) {
            let (la, lb) = (lineal(a, ancho: ancho, alto: alto, en: cs), lineal(b, ancho: ancho, alto: alto, en: cs))
            var (malas, maxCod, maxLin) = (0, 0, Float(0))
            for i in a.indices where cuentan(i / 3) {
                let d = abs(Int(a[i]) - Int(b[i]))
                maxCod = max(maxCod, d)
                if d > 64 {
                    let dl = abs(la[i] - lb[i])
                    maxLin = max(maxLin, dl)
                    let p = (i / 3) * 3
                    let suma = abs(lb[p]) + abs(lb[p + 1]) + abs(lb[p + 2])
                    if dl > 4e-6 + pasosMatriz * suma / 65536 { malas += 1 }
                }
            }
            return (malas, maxCod, maxLin)
        }
        // C1: convertir. Cada exportación, leída por ColorSync en el espacio del original, vuelve al original.
        for (f, destinos) in [("srgb_8.png", EspacioColor.allCases), ("p3_16.tif", [.displayP3, .rec2020, .proPhoto])] {
            let url = fixtures.appendingPathComponent(f)
            guard let (ref, refPx) = pixelesImageIO(url) else { exige(false, "\(f): ImageIO"); continue }
            let s = try SesionMotor(ruta: url.path)
            for e in destinos {
                let dest = tmp.appendingPathComponent("c1-\(e.rawValue)-\(f).tif")
                let inf = try s.exportar(neutro, a: dest.path, formato: .tiff16, espacio: e)
                guard let (exp, _) = pixelesImageIO(dest) else { exige(false, "\(f) → \(e): ImageIO no la lee"); continue }
                exige(inf.profile == nombre[e.rawValue], "\(f) → \(e.rawValue): exportado en «\(inf.profile ?? "?")»")
                let r = comparar(pixeles16(exp, en: ref.colorSpace!), refPx, ancho: ref.width, alto: ref.height,
                                 en: ref.colorSpace!)
                print("    C1 \(f) → \(e.rawValue): máx \(r.max)/65535; \(r.malas) muestras fuera (peor en lineal, \(String(format: "%.2e", r.lin)))")
                exige(r.malas == 0, "C1 \(f) → \(e.rawValue): \(r.malas) muestras fuera de la tolerancia")
            }
        }
        // S3: asignar. Los códigos de srgb_8.png leídos como X, exportados a Rec.2020 y leídos por ColorSync en X,
        // vuelven a ser los mismos, en los píxeles que ColorSync, con los códigos como X, deja dentro de Rec.2020.
        let url = fixtures.appendingPathComponent("srgb_8.png")
        guard let (ref, refPx) = pixelesImageIO(url) else { throw NSError(domain: "S3: ImageIO no lee srgb_8.png", code: 1) }
        let s = try SesionMotor(ruta: url.path)
        for e in EspacioColor.allCases {
            let doc = try neutro.asignando(e)
            exige(doc.asignado == e, "\(e.rawValue): el documento no lleva la asignación")
            let destX = tmp.appendingPathComponent("s3-\(e.rawValue).tif")
            let infX = try s.exportar(doc, a: destX.path, formato: .tiff16)
            exige(infX.profile == nombre[e.rawValue], "S2 \(e.rawValue): sin pedirlo, exportado en «\(infX.profile ?? "?")»")
            let destR = tmp.appendingPathComponent("s3-\(e.rawValue)-rec2020.tif")
            _ = try s.exportar(doc, a: destR.path, formato: .tiff16, espacio: .rec2020)
            guard let (expX, _) = pixelesImageIO(destX), let csX = expX.colorSpace, let (expR, _) = pixelesImageIO(destR)
            else { exige(false, "S3 \(e.rawValue): ImageIO"); continue }
            let linX = lineal(refPx, ancho: ref.width, alto: ref.height, en: csX)
            let enGama = (0..<(ref.width * ref.height)).map { p in (0..<3).allSatisfy { (-1e-6...(1 + 1e-6)).contains(linX[p * 3 + $0]) } }
            let n = enGama.filter { $0 }.count
            let r = comparar(pixeles16(expR, en: csX), refPx, ancho: ref.width, alto: ref.height, en: csX,
                             pasosMatriz: 2, cuentan: { enGama[$0] })
            let mapa = try s.mapaCaptura(doc, ladoMayor: 0)
            print("    S3 \(e.rawValue): \(n) píxeles en la gama de trabajo según ColorSync (\(ref.width * ref.height - n) fuera; el motor cuenta \(mapa.fueraDeGama)); máx \(r.max)/65535; \(r.malas) muestras fuera (peor en lineal, \(String(format: "%.2e", r.lin)))")
            exige(n >= 1000, "S3 \(e.rawValue): sólo \(n) píxeles en la gama")
            exige(r.malas == 0, "S3 \(e.rawValue): \(r.malas) muestras fuera de la tolerancia")
        }
    } catch { exige(false, "gestión de color: \(error)") }

    seccion("carrete (A4): la interpretación del carrete llega a cada fotograma que la sigue; una excepción conserva la suya")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("carrete.sqlite").path)
        let origen = fixtures.appendingPathComponent("gris_16.png")
        let copia = tmp.appendingPathComponent("gris_16_b.png")
        try? FileManager.default.removeItem(at: copia)
        try FileManager.default.copyItem(at: origen, to: copia)
        let (s1, s2) = (try SesionMotor(ruta: origen.path), try SesionMotor(ruta: copia.path))
        let car = try lib.crearCarrete(DatosCarrete(name: "HP5"))
        let (f1, f2) = (try lib.anadir(s1, carrete: car.id), try lib.anadir(s2, carrete: car.id))
        // La medida del fotograma 1 pasa a ser la del carrete.
        let medido = try s1.medirNegativo(try DocumentoRevelado.neutro().conMaterial("negative_bw"))
        exige(try lib.compartirInterpretacion(carrete: car.id, de: medido) == 0, "sin versiones, ninguna cambia")
        exige(try lib.interpretacionCompartida(carrete: car.id)?.contains("\"measured\":{") == true,
              "el carrete no guarda la medida")
        // Cada fotograma empieza con ella y su primera versión la sigue.
        let inicial = try lib.documentoInicial(foto: f2.id)
        exige(inicial.material == "negative_bw", "el documento inicial no trae la interpretación del carrete")
        try lib.guardar(try inicial.fijando("light.exposure", 0.5), foto: f2.id)
        try lib.guardar(try lib.documentoInicial(foto: f1.id), foto: f1.id)
        let (v1, v2) = (try lib.versiones(foto: f1.id)[0], try lib.versiones(foto: f2.id)[0])
        exige(v1.follows_roll && v2.follows_roll, "la primera versión no sigue al carrete")
        // Otra interpretación para el carrete: la toman los dos, con su revelado intacto, y lo que se ve cambia.
        let cambiadas = try lib.compartirInterpretacion(carrete: car.id, de: try medido.fijando("negative.exposure", 1.0))
        exige(cambiadas == 2, "cambiaron \(cambiadas) versiones, no 2")
        guard case let .proceso2(d2)? = try lib.documento(foto: f2.id) else { throw CedarError(codigo: 99, mensaje: "sin revelado") }
        exige(try d2.valor("negative.exposure") == 1.0, "el fotograma 2 no tomó la interpretación del carrete")
        exige(try d2.valor("light.exposure") == 0.5, "el carrete cambió el revelado del fotograma 2")
        let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
        let antes = pixeles16(try s2.revelar(try inicial.fijando("light.exposure", 0.5), ladoMayor: 64, bits: 16), en: p3)
        let despues = pixeles16(try s2.revelar(d2, ladoMayor: 64, bits: 16), en: p3)
        exige(antes != despues, "con otra interpretación del carrete, el fotograma 2 se ve igual")
        // Una excepción conserva la suya cuando el carrete vuelve a cambiar.
        exige(try !lib.seguirCarrete(version: v2.id, false).follows_roll, "la excepción sigue al carrete")
        try lib.compartirInterpretacion(carrete: car.id, de: try medido.fijando("negative.exposure", -1.0))
        guard case let .proceso2(e2)? = try lib.documento(foto: f2.id) else { throw CedarError(codigo: 99, mensaje: "sin revelado") }
        exige(try e2.valor("negative.exposure") == 1.0, "la excepción tomó la interpretación del carrete")
        // Guardar otra interpretación en una que sigue al carrete: error que dice qué hacer, y nada cambia.
        do {
            try lib.guardar(try medido.fijando("negative.exposure", 3.0), foto: f1.id)
            exige(false, "guardar otra interpretación en una versión que sigue al carrete pasó")
        } catch let e as CedarError {
            exige(e.tipo == .biblioteca && e.mensaje.contains("excepción"), "\(e.tipo): \(e.mensaje)")
        }
        guard case let .proceso2(d1)? = try lib.documento(foto: f1.id) else { throw CedarError(codigo: 99, mensaje: "sin revelado") }
        exige(try d1.valor("negative.exposure") == -1.0, "el guardado rechazado cambió el fotograma 1")
    } catch { exige(false, "\(error)") }

    seccion("deshacer lo que separó una foto de su carrete la devuelve (DT105)")
    do {
        struct Roto: DocumentoMotor { func json() -> String { "{\"schema\":2,\"develop\":{\"light\":{\"exposure\":99}}}" } }
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("aparte.sqlite").path)
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("gris_16.png").path)
        let car = try lib.crearCarrete(DatosCarrete(name: "FP4"))
        let f = try lib.anadir(s, carrete: car.id)
        let base = try s.medirNegativo(try DocumentoRevelado.neutro().conMaterial("negative_bw"))
        let otro = try base.fijando("negative.exposure", 1)
        func sigue() throws -> Bool? { try lib.versiones(foto: f.id).first(where: \.current)?.follows_roll }
        func doc() throws -> Documento? { try lib.documento(foto: f.id) }
        // Un carrete que no comparte: se guarda como siempre y no hay nada a lo que volver.
        exige(try !lib.guardarAparte(base, en: f) && sigue() == false && !lib.volverAlCarrete(f), "sin compartir, algo se separa")
        try lib.compartirInterpretacion(carrete: car.id, de: base)
        exige(try lib.volverAlCarrete(f) && sigue() == true && doc() == .proceso2(base), "con lo mismo que el carrete, no lo sigue")
        // La luz no separa; la conversión, sí; y con lo de antes, vuelve.
        let conLuz = try base.fijando("light.exposure", 0.5)
        exige(try !lib.guardarAparte(conLuz, en: f) && sigue() == true && doc() == .proceso2(conLuz), "un cambio de luz separa la foto")
        exige(try lib.guardarAparte(otro, en: f) && sigue() == false && doc() == .proceso2(otro), "otra conversión no la separa o no se guarda")
        exige(try !lib.guardarAparte(try otro.fijando("light.exposure", 1), en: f), "una que ya está aparte se separa otra vez")
        exige(try !lib.volverAlCarrete(f) && sigue() == false, "con otra conversión, vuelve al carrete")
        exige(try !lib.guardarAparte(conLuz, en: f) && sigue() == false && lib.volverAlCarrete(f) && sigue() == true && doc() == .proceso2(conLuz),
              "con lo de antes no vuelve, o cambia")
        // El motor no lo acepta: sigue como estaba.
        do {
            try lib.guardarAparte(Roto(), en: f)
            exige(false, "un documento que no vale se guardó")
        } catch { exige(try sigue() == true && doc() == .proceso2(conLuz), "un guardado que falla la deja separada") }
        // El carrete pasa a compartir otra: deshacer no la vuelve a enganchar, que le cambiaría el aspecto.
        exige(try lib.guardarAparte(otro, en: f), "no se separa")
        try lib.compartirInterpretacion(carrete: car.id, de: try base.fijando("negative.exposure", -1))
        exige(try !lib.guardarAparte(conLuz, en: f) && !lib.volverAlCarrete(f) && sigue() == false && doc() == .proceso2(conLuz),
              "con otra interpretación en el carrete, vuelve o cambia")
        // Una foto que aún no tiene versión: la primera sigue al carrete si trae la suya, y si no, cuenta como separada.
        let copia = tmp.appendingPathComponent("gris_16_c.png")
        try? FileManager.default.removeItem(at: copia)
        try FileManager.default.copyItem(at: fixtures.appendingPathComponent("gris_16.png"), to: copia)
        let nueva = try lib.anadir(try SesionMotor(ruta: copia.path), carrete: car.id)
        let inicial = try lib.documentoInicial(foto: nueva.id)
        exige(try lib.guardarAparte(otro, en: nueva), "la primera versión con otra conversión no cuenta como separada")
        try lib.guardar(inicial, foto: nueva.id)
        exige(try lib.volverAlCarrete(nueva), "la que no tenía versión no vuelve al carrete")
        // Suelta.
        let suelta = try lib.colocar(foto: nueva.id, carrete: nil, numero: nil)
        exige(try !lib.guardarAparte(otro, en: suelta) && !lib.volverAlCarrete(suelta), "una foto suelta se separa o vuelve")
    } catch { exige(false, "\(error)") }

    seccion("versiones (I13.3, E5): crear, leer, elegir, renombrar y borrar, de ida y vuelta por el motor")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("versiones.sqlite").path)
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("gris_16.png").path)
        let f = try lib.anadir(s)
        let d0 = try DocumentoRevelado.neutro().fijando("light.exposure", 0.5)
        let d1 = try d0.fijando("light.exposure", 1.0)
        try lib.guardar(d0, foto: f.id)
        let principal = try lib.versiones(foto: f.id)[0]
        let prueba = try lib.crearVersion(foto: f.id, nombre: "Prueba", d1)
        let principalAhora = try lib.versiones(foto: f.id).first { $0.id == principal.id }
        exige(prueba.current && prueba.name == "Prueba" && principalAhora?.current == false, "la versión nueva no es la actual")
        exige(try lib.documento(foto: f.id) == .proceso2(d1), "la actual no tiene el documento de la nueva")
        exige(try lib.documento(version: principal.id) == .proceso2(d0), "crear otra cambió el documento de la primera")
        _ = try lib.elegirVersion(principal.id)
        let (actualDoc, otraDoc) = (try lib.documento(foto: f.id), try lib.documento(version: prueba.id))
        exige(actualDoc == .proceso2(d0) && otraDoc == .proceso2(d1), "elegir otra versión cambió algún documento")
        exige(try lib.renombrarVersion(prueba.id, nombre: "  Prueba 2 ").name == "Prueba 2", "renombrar no recorta o no cambia el nombre")
        func error(_ f: () throws -> Void) -> String {
            do { try f(); return "pasó" } catch { return "\(error)" }
        }
        // Lo que se lee en la app (T023): la frase, sin el tipo de error del motor ni el número interno de la foto.
        let repetido = error { try lib.renombrarVersion(prueba.id, nombre: principal.name) }
        exige(repetido == "la foto ya tiene una versión «\(principal.name)»", "renombrar con un nombre repetido: \(repetido)")
        let vacio = error { try lib.renombrarVersion(prueba.id, nombre: "   ") }
        exige(vacio.contains("necesita un nombre"), "renombrar sin nombre: \(vacio)")
        let creadaRepetida = error { _ = try lib.crearVersion(foto: f.id, nombre: "Prueba 2", d0) }
        exige(creadaRepetida == "la foto ya tiene una versión «Prueba 2»", "crear con un nombre repetido: \(creadaRepetida)")
        let sinControl = error { _ = try d0.fijando("light.no_existe", 1) }
        exige(sinControl.contains("no_existe") && !sinControl.contains("documento de edición"), "un control que no existe: \(sinControl)")
        do { _ = try SesionMotor(ruta: "/no/existe.tif") } catch {
            exige("\(error)".hasPrefix("error de lectura o escritura: ") && frase(error).hasPrefix("Error de lectura"), "uno de disco: \(error)")
        }
        exige(frase(CedarError(codigo: 9, mensaje: "error de la biblioteca: el carrete ya tiene un fotograma 1")) == "El carrete ya tiene un fotograma 1",
              "la frase de un error")
        let actual = error { try lib.borrarVersion(principal.id) }
        let quedan = try lib.versiones(foto: f.id).count
        exige(actual.contains("es la versión actual") && quedan == 2, "borrar la actual: \(actual), quedan \(quedan)")
        try lib.borrarVersion(prueba.id)
        let (ids, final) = (try lib.versiones(foto: f.id).map(\.id), try lib.documento(foto: f.id))
        exige(ids == [principal.id] && final == .proceso2(d0), "borrar la otra no la quitó o cambió la actual")
    } catch { exige(false, "versiones: \(error)") }

    comprobarInspector()
    comprobarCuantizar()
    comprobarPerfilYBlancoYNegro()
    comprobarPegarPorGrupos()
    comprobarPresets()
    comprobarPresetsLightroom()
    await comprobarMuestras()
    comprobarNegativoAvanzado()
    comprobarNegativoColor()
    comprobarMotas()
    comprobarTecnico()
    comprobarOpcionesDeSalida()
    comprobarGris()
    comprobarRecetasDeExportacion()
    comprobarLotes()
    comprobarCamposDeExportacion()
    comprobarNombresYDestino()
    comprobarRecetasDeRevelado()
    comprobarCantidadYFavoritas()
    comprobarRecorte()
    comprobarMascaras()
    comprobarManosDeMascaras()
comprobarPincel()
comprobarRangos()
    comprobarGuias()
    comprobarRepartoDeContactos()
    comprobarHojaDeContactos()
    comprobarElegir()
    comprobarClicZoom()
    comprobarAutomatico()
    comprobarCurva()
    await comprobarColorPunto()
    comprobarSecciones()
    comprobarVarias()
    comprobarLeer()
    comprobarComparar()
    comprobarZoomYRejilla()
    comprobarHistorial()
    comprobarCopiasBiblioteca()
    await comprobarMarcasEnLaBiblioteca()
    comprobarQuitar()
    comprobarOriginalesQueFaltan()
    comprobarOtrosDiscos(fixtures)
    comprobarFotoCopiada(fixtures)
    comprobarAjustesMascara()
    comprobarAjustesDeLightroom()
    do { try comprobarDatosFoto() } catch { exige(false, "datos de la foto: \(error)") }
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        await comprobarSuperficieVista(s, try DocumentoRevelado.neutro().fijando("light.exposure", 0.4))
    } catch { exige(false, "\(error)") }
    comprobarVistaRecorte()
    comprobarAsasConTeclado()
    comprobarLetrerosYCursores()
    comprobarProporcionRecordada()
    comprobarGeometria()
    comprobarProporcionesPropias()
}


/// I13.1: lo que el inspector de la app lee del motor, por la frontera, tal como lo decodifica CedarKit.
func comprobarInspector() {
    seccion("el inspector del revelado por la frontera (I13.1): secciones, escalas, dependencias, modo avanzado y restablecer")
    do {
        let bn = try SeccionInspector.de(material: "negative_bw")
        exige(bn.first?.id == "negativo" && bn.first?.interpretacion == true, "en B/N la primera sección es la conversión: \(bn.first?.id ?? "nada")")
        let idsBN = Set(bn.flatMap { $0.controles.map(\.id) })
        exige(idsBN.contains("negative.range") && !idsBN.contains("wb.temp"), "en B/N, la conversión sí y el balance no")
        let dig = try SeccionInspector.de(material: "digital")
        let todos = dig.flatMap(\.controles)
        exige(!dig.contains { $0.interpretacion } && !todos.contains { $0.id.hasPrefix("negative.") }, "un digital sin conversión")
        exige(Set(todos.map(\.id)).count == todos.count, "un control repetido en el inspector")
        guard let temp = todos.first(where: { $0.id == "wb.temp" }), let exp = todos.first(where: { $0.id == "light.exposure" }),
              let radio = todos.first(where: { $0.id == "detail.sharpenRadius" })
        else { exige(false, "faltan la temperatura, la exposición o el radio del enfoque"); return }
        exige(temp.escala == "temperatura_relativa" && temp.min == -100 && temp.max == 100 && temp.defecto == 0,
              "la temperatura no se enseña relativa: \(temp)")
        exige(try temp.enseñado(6500) == 0, "6500 K no se enseña como 0")
        exige(abs(try temp.delDocumento(50) - 1e6 / (1e6 / 6500 - 40)) < 1e-9, "50 no vuelve a su temperatura")
        exige(temp.texto(12) == "+12" && temp.texto(-7) == "-7" && temp.texto(0) == "0", "el texto de la temperatura: \(temp.texto(12))")
        let exp15 = try exp.delDocumento(1.5)
        exige(exp.escala == "directa" && exp15 == 1.5, "la exposición no es directa")
        exige(exp.decimales >= 1 && exp.texto(1.5).hasPrefix("+1,5"), "el texto de la exposición con coma: \(exp.texto(1.5))")
        exige(radio.depende?.control == "detail.sharpenAmount" && radio.depende?.motivo.isEmpty == false && !radio.esencial,
              "la dependencia del radio del enfoque: \(String(describing: radio.depende))")
        let rango = bn.flatMap(\.controles).first { $0.id == "negative.range" }
        exige(rango?.depende?.avanzado == true, "el rango del negativo no depende del modo avanzado")
        // B1: el negativo color, con la conversión entera (también temperatura, tinte y saturación) y el balance.
        let nc = try SeccionInspector.de(material: "negative_colour")
        let idsColor = Set(nc.flatMap { $0.controles.map(\.id) })
        exige(nc.first?.id == "negativo" && idsColor.isSuperset(of: ["negative.temp", "negative.range", "wb.temp"])
              && !idsBN.contains("negative.temp"), "el inspector del negativo color: \(nc.first?.id ?? "nada")")
        // T095: el virado de la copia, sólo con color; su tono pide la conversión avanzada y su cantidad.
        let copia = nc.first { $0.id == "copia" }, tono = copia?.controles.first { $0.id == "negative.highlightHue" }?.depende
        exige(copia?.interpretacion == true && copia?.controles.count == 9 && !bn.contains { $0.id == "copia" } && idsBN.contains("negative.shadowRolloff"),
              "el virado de la copia: \(copia?.controles.map(\.id) ?? [])")
        exige(tono?.avanzado == true && tono?.control == "negative.highlightAmount" && tono?.motivo.contains("«Avanzada»") == true,
              "la dependencia del tono de un virado: \(String(describing: tono))")
        do {
            _ = try SeccionInspector.de(material: "negative_color")
            exige(false, "un material desconocido (negative_color) dio inspector")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        // El modo avanzado y «Restablecer», que deja la interpretación.
        let doc = try DocumentoRevelado.neutro().conMaterial("negative_bw")
        exige(!doc.avanzado, "un negativo nuevo empieza en Avanzado")
        let av = try doc.conAvanzado(true)
        exige(av.avanzado, "conAvanzado(true) no lo dejó en Avanzado")
        let r = try av.fijando("light.exposure", 1).sinRevelado()
        let expR = try r.valor("light.exposure")
        exige(r.avanzado && r.material == "negative_bw" && expR == 0, "restablecer cambió la interpretación o no volvió a cero")
        do {
            _ = try DocumentoRevelado.neutro().conAvanzado(true)
            exige(false, "el modo avanzado en un digital pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "\(error)") }
}

/// T020: el deslizador del revelado va sin `step:` (NSSlider rehacía una marca por paso en cada maquetado, cientos por
/// control, y cambiar de foto paraba el hilo principal segundos), y el valor se lleva a la rejilla del paso a mano. Lo que
/// sale tiene que ser lo que daba el `step:`: dentro del rango, en la rejilla (o en el extremo), el punto más cercano, y
/// estable al repetirlo.
func comprobarCuantizar() {
    seccion("el valor de un deslizador, a la rejilla de su paso sin las marcas de NSSlider (T020)")
    do {
        let todos = try (SeccionInspector.de(material: "digital") + SeccionInspector.de(material: "negative_bw")).flatMap(\.controles)
        var semilla: UInt64 = 0x9E37_79B9_7F4A_7C15
        func azar() -> Double {
            semilla = semilla &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double(semilla >> 11) / Double(1 << 53)
        }
        var malos: [String] = []
        var marcas = 0
        for c in todos {
            marcas = max(marcas, Int(((c.max - c.min) / c.paso).rounded()) + 1)
            let ancho = c.max - c.min
            for _ in 0..<400 {
                let v = c.min - 0.1 * ancho + azar() * 1.2 * ancho
                let q = c.cuantizar(v)
                let k = (q - c.min) / c.paso
                let enRejilla = abs(k - k.rounded()) < 1e-6 || q == c.max
                let cercano = v < c.min || v > c.max || abs(q - v) <= c.paso / 2 + 1e-9 * max(1, abs(v)) || q == c.max
                if !(q >= c.min && q <= c.max && enRejilla && cercano && c.cuantizar(q) == q) {
                    malos.append("\(c.id) \(v) → \(q)")
                }
            }
            if c.cuantizar(.nan) != c.defecto { malos.append("\(c.id) NaN → \(c.cuantizar(.nan))") }
        }
        exige(malos.isEmpty, "fuera de la rejilla, del rango o lejos: \(malos.prefix(5))")
        exige(marcas > 100, "ningún control con más de 100 pasos: el hueco de T020 no venía de aquí (\(marcas))")
    } catch { exige(false, "\(error)") }
}

func comprobarPerfilYBlancoYNegro() {
    seccion("el perfil y el blanco y negro por la frontera (I13.2, D5 y D6)")
    do {
        let dig = try SeccionInspector.de(material: "digital")
        let perfil = dig.first
        exige(perfil?.id == "perfil" && perfil?.perfiles?.count == 22 && perfil?.tratamiento == true,
              "un digital empieza por «Perfil y tratamiento», con los 22 perfiles y el tratamiento: \(perfil?.id ?? "nada")")
        exige(perfil?.perfiles?.first?.id == "lc.color", "el primer perfil no es el de por defecto")
        exige(dig.filter { $0.perfiles != nil }.count == 1, "los perfiles, en más de una sección")
        let todos = dig.flatMap(\.controles)
        let intensidad = todos.first { $0.id == "profile.amount" }, rojos = todos.first { $0.id == "bw.red" }
        let sat = todos.first { $0.id == "color.saturation" }, exp = todos.first { $0.id == "light.exposure" }
        exige(intensidad?.depende?.perfil == true && rojos?.depende?.bn == true, "las dependencias del perfil y de la mezcla B/N")
        exige(sat?.soloColor?.isEmpty == false && exp?.soloColor == nil, "la marca «sólo en color»")
        let bn = try SeccionInspector.de(material: "negative_bw")
        exige(bn.first { $0.id == "perfil" }?.tratamiento == false, "un negativo B/N ofrece el tratamiento")
        exige(!bn.flatMap(\.controles).contains { $0.id.hasPrefix("bw.") }, "la mezcla B/N en un negativo B/N")
        // El documento: perfil, tratamiento y lo que la app lee de ellos.
        let d = try DocumentoRevelado.neutro()
        let a0 = try d.aspecto()
        exige(a0.perfil == "lc.color" && !a0.bn && a0.mezclaBnNeutra && a0.intensidad == 100, "el aspecto neutro: \(a0)")
        let f = try d.conPerfil("lc.bw.red-filter").aspecto()
        exige(f.bn && f.bnPorPerfil && !f.tratamientoBn && !f.mezclaBnNeutra, "un perfil B/N con su mezcla: \(f)")
        let t = try d.conBlancoYNegro(true).aspecto()
        exige(t.bn && t.tratamientoBn && !t.bnPorPerfil && t.mezclaBnNeutra, "el tratamiento B/N: \(t)")
        // El proceso (T094): en blanco y negro, el mezclador sólo actúa en una foto de antes, y con mezcla.
        let rojo = todos.first { $0.id == "mixer.red.sat" }
        let vieja = try DocumentoRevelado(json: d.texto.replacingOccurrences(of: #""process":\s*[0-9]+"#, with: #""process":19"#, options: .regularExpression))
        exige(try vieja.aspecto().procesoDeAntes && !a0.procesoDeAntes && vieja.conProcesoActual() == d && d.conProcesoActual() == d, "el proceso de una foto de antes")
        if let rojo, let sat {
            let mezcla = try d.conBlancoYNegro(true).fijando("bw.red", 40).aspecto(), suya = try vieja.conBlancoYNegro(true).fijando("bw.red", 40).aspecto()
            exige(mezcla.motivoEnBn(rojo) == rojo.nuncaEnBn && rojo.nuncaEnBn != nil && suya.motivoEnBn(rojo) == nil, "el mezclador en blanco y negro, con mezcla")
            exige(t.motivoEnBn(sat) == sat.soloColor && mezcla.motivoEnBn(sat) == nil && a0.motivoEnBn(rojo) == nil, "la saturación en blanco y negro")
        } else { exige(false, "falta mixer.red.sat o color.saturation") }
        do {
            _ = try d.conPerfil("lc.inventado")
            exige(false, "un perfil desconocido pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        do {
            _ = try d.conMaterial("negative_bw").conBlancoYNegro(true)
            exige(false, "el tratamiento en un negativo B/N pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "\(error)") }
}

// La que necesita el bucle del hilo principal, antes de dejarlo esperando a las demás.
comprobarDeshacer()

let fin = DispatchSemaphore(value: 0)
Task.detached { await ejecutar(); fin.signal() }
fin.wait()
// Acaba con `exit`: la GPU se cierra antes (Lightcraft #620: salir con trabajo dentro del driver revienta allí).
exige(cerrarGPU(), "al acabar, el cierre de la GPU venció con trabajo dentro del driver")
print(fallos.isEmpty ? "CedarChecks: \(hechas) comprobaciones, 0 fallos" : "CedarChecks: \(fallos.count) de \(hechas) FALLAN")
try? FileManager.default.removeItem(at: tmp)
exit(fallos.isEmpty ? 0 : 1)

func comprobarPegarPorGrupos() {
    seccion("copiar y pegar por grupos por la frontera (I13.2, D3)")
    do {
        let grupos = try GrupoAjustes.lista()
        exige(grupos.count == 23 && grupos.first?.id == "profile" && grupos.first?.nombre == "Perfil", "la lista de grupos: \(grupos.prefix(2))")
        exige(grupos.filter { !$0.porDefecto }.map(\.id) == ["crop", "masks", "spots", "redEye", "lensBlur", "negativeMeasurement"],
              "los que no se marcan por defecto: \(grupos.filter { !$0.porDefecto }.map(\.id))")
        let neutro = try DocumentoRevelado.neutro()
        let origen = try neutro.fijando("light.exposure", 1).fijando("color.saturation", 30)
        let p = try neutro.pegando(origen, grupos: ["color"])
        let (sat, exp) = (try p.documento.valor("color.saturation"), try p.documento.valor("light.exposure"))
        exige(!p.conversionSinPegar && sat == 30 && exp == 0, "pegar «Color»: saturación \(sat), exposición \(exp)")
        let negativo = try origen.conMaterial("negative_bw")
        let q = try neutro.pegando(negativo, grupos: ["convertNegative", "light"])
        let expQ = try q.documento.valor("light.exposure")
        exige(q.conversionSinPegar && q.documento.material == "digital" && expQ == 1,
              "la conversión de un negativo a un digital: \(q.conversionSinPegar) \(q.documento.material)")
        let dicho = [["light", "convertNegative"], ["negativeMeasurement", "convertNegative"], ["negative"], ["light", "negativeMeasurement"]]
        exige(dicho.map(GrupoAjustes.delNegativo) == Array(repeating: "La conversión del negativo", count: 3) + ["La medida del escaneo"],
              "lo que se dice que no viajó: \(dicho.map(GrupoAjustes.delNegativo))")
        do {
            _ = try neutro.pegando(origen, grupos: ["inventado"])
            exige(false, "un grupo desconocido pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "pegar por grupos: \(error)") }
}

func comprobarPresets() {
    seccion("presets de fábrica por la frontera (I13.2, D4)")
    do {
        let l = try Presets.lista()
        exige(l.grupos.count == 11 && l.presets.count == 47, "cuántos: \(l.grupos.count) grupos, \(l.presets.count) presets")
        exige(l.grupos.map(\.id).first == "Color" && l.grupos.first(where: { $0.id == "B&W" })?.nombre == "Blanco y negro",
              "los grupos: \(l.grupos.prefix(3))")
        exige(l.grupos.reduce(0) { $0 + l.de($1.id).count } == 47, "cada preset en un grupo de la lista")
        let neutro = try DocumentoRevelado.neutro()
        // «Color vivo» (Vivid Pop) lleva el contraste a 18; la cantidad se compone sobre el documento dado.
        for (cantidad, esperado) in [(100.0, 18.0), (50.0, 9.0), (200.0, 36.0)] {
            let v = try neutro.conPreset("lc.vivid-pop", cantidad: cantidad).valor("light.contrast")
            exige(v == esperado, "«Color vivo» al \(cantidad) %: contraste \(v)")
        }
        exige(try neutro.conPreset("lc.vivid-pop", cantidad: 0) == neutro, "al 0 % no cambia nada")
        let negativo = try neutro.conMaterial("negative_bw")
        exige(try negativo.conPreset("lc.bw-sepia", cantidad: 100).material == "negative_bw", "la interpretación se queda")
        for (id, cantidad) in [("lc.no-existe", 100.0), ("lc.vivid-pop", 250.0)] {
            do {
                _ = try neutro.conPreset(id, cantidad: cantidad)
                exige(false, "\(id) al \(cantidad) % pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        }
        // T050: cada receta de cámara señala un preset de la lista, y su ficha llega entera.
        let recetas = try RecetaCamara.lista()
        exige(recetas.map(\.nombre) == ["Eggers", "Eggers en color", "Wes Anderson", "Estilo Tri-X", "Estilo Double-X"], "las recetas: \(recetas.map(\.nombre))")
        for r in recetas {
            exige(l.presets.first { $0.id == r.preset }?.nombre == r.nombre, "«\(r.nombre)» señala \(r.preset)")
            exige(r.ajustes.count == (["Wes Anderson", "Eggers en color"].contains(r.nombre) ? 16 : 15) && r.ajustes.first?.menu == "FILM SIMULATION" && !r.probada, "la ficha de «\(r.nombre)»: \(r.ajustes.count)")
        }
        exige(recetas.first?.ajustes.first?.valor == "ACROS+G FILTER", "la simulación de Eggers")
    } catch { exige(false, "presets: \(error)") }
}

/// T055: las fotos de muestra están todas y son las suyas; cada preset enseña algo, y algo distinto de los demás; y lo que
/// se enseña es, píxel a píxel, lo que da el motor para esa foto importada en una biblioteca con el preset puesto.
func comprobarMuestras() async {
    seccion("muestras de presets y recetas (T055)")
    func bytes(_ i: CGImage) -> Data { (i.dataProvider?.data as Data?) ?? Data() }
    do {
        let hay = try FileManager.default.contentsOfDirectory(atPath: FotoMuestra.carpeta.path).filter { $0.hasSuffix(".jpg") }
        exige(Set(hay) == Set(FotoMuestra.todas.map { $0.id + ".jpg" }) && FotoMuestra.todas.count == 6, "las fotos de la carpeta: \(hay.sorted())")
        // cada nombre abre su foto, y no otra: contra la huella con que se bajaron
        let huellas = Set(try String(contentsOf: FotoMuestra.carpeta.appendingPathComponent("SHA256SUMS"), encoding: .utf8).split(separator: "\n").map(String.init))
        for f in FotoMuestra.todas {
            let h = SHA256.hash(data: try Data(contentsOf: f.url)).map { String(format: "%02x", $0) }.joined()
            exige(huellas.contains("\(h)  \(f.id).jpg"), "«\(f.nombre)» no abre \(f.id).jpg, o no es la que se bajó")
        }
        let l = try Presets.lista()
        let muestrario = Muestrario(gpu: false)
        // Cada preset sobre las dos fotos con más colores: distinto del original y de los demás en alguna.
        var vistos: [[Data]: String] = [:]
        for p in [nil] + l.presets.map(Optional.some) {
            var clave: [Data] = []
            for f in FotoMuestra.todas where ["mercado", "retrato_interior"].contains(f.id) {
                clave.append(bytes(try await muestrario.imagen(f, p.map { .fabrica($0.id) } ?? .original, lado: 200).cg))
            }
            exige(clave.allSatisfy { !$0.isEmpty }, "\(p?.nombre ?? "el original"): sin píxeles")
            if let otro = vistos[clave] { exige(false, "«\(p?.nombre ?? "")» se ve igual que \(otro)") }
            vistos[clave] = p.map { "«\($0.nombre)»" } ?? "el original"
        }
        exige(vistos.count == 48, "imágenes distintas: \(vistos.count) de 48")
        // Lo mismo que la foto en la biblioteca, en cada foto y con un estilo de cada clase.
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("muestras.sqlite").path)
        let ajustes = #"{"light": {"contrast": 30.0}, "color": {"saturation": -20.0}}"#
        for f in FotoMuestra.todas {
            let s = try SesionMotor(ruta: f.url.path)
            let foto = try lib.anadir(s)
            exige(max(s.info.width, s.info.height) >= 960, "\(f.id): \(s.info.width) × \(s.info.height)")
            let inicial = try lib.documentoInicial(foto: foto.id)
            for (e, d) in [(EstiloMuestra.original, inicial), (.fabrica("cl.wes-anderson"), try inicial.conPreset("cl.wes-anderson", cantidad: 100)),
                           (.importado(id: "x", ajustes: ajustes), try inicial.conAjustes(ajustes, cantidad: 100))] {
                let m = try await muestrario.imagen(f, e, lado: 5000).cg, b = try s.revelar(d, ladoMayor: max(s.info.width, s.info.height))
                exige(bytes(m) == bytes(b) && m.width == s.info.width, "\(f.id), \(e): la muestra no es lo que da la foto en la biblioteca")
            }
        }
    } catch { exige(false, "muestras: \(error)") }
}

/// T047: la carpeta de los presets de Lightroom. Lo que se importa se vuelve a leer igual, nada pisa a nada, un nombre no se
/// sale de la carpeta y lo que no se trae se dice.
func comprobarPresetsLightroom() {
    seccion("presets de Lightroom y Camera Raw (T047)")
    let fm = FileManager.default
    let dir = fm.temporaryDirectory.appendingPathComponent("cedar-presets-\(UUID().uuidString)")
    defer { try? fm.removeItem(at: dir) }
    func xmp(_ campos: String, _ dentro: String = "") -> Data {
        Data("""
        <x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" \(campos)>\(dentro)</rdf:Description></rdf:RDF></x:xmpmeta>
        """.utf8)
    }
    do {
        let origen = dir.appendingPathComponent("origen/Pack de calle"), c = CarpetaPresets(dir.appendingPathComponent("Presets"))
        try fm.createDirectory(at: origen, withIntermediateDirectories: true)
        exige(c.lista().presets.isEmpty && c.lista().fallos.isEmpty, "una carpeta que no existe está vacía")
        try Data(try PresetEscrito.de(.fabrica("cl.eggers"), nombre: "Eggers", grupo: "../../fuera").xmp.utf8).write(to: origen.appendingPathComponent("a.xmp"))
        try xmp("crs:Contrast2012=\"+20\"", "<crs:RetouchAreas><rdf:Seq><rdf:li crs:Method=\"x\"/></rdf:Seq></crs:RetouchAreas>").write(to: origen.appendingPathComponent("Calle.xmp"))
        try Data("s = { title = \"Viejo\", value = { settings = { Vibrance = 12 } } }".utf8).write(to: origen.appendingPathComponent("viejo.lrtemplate"))
        try Data("roto".utf8).write(to: origen.appendingPathComponent("roto.xmp"))
        let movil = dir.appendingPathComponent("Movil.dng"), calle = dir.appendingPathComponent("Calle.xmp")
        try (Data("II*".utf8) + xmp("crs:Saturation=\"-15\"")).write(to: movil)
        let r = c.importar([origen, movil])
        exige(Set(r.nuevos) == ["Eggers", "Calle", "Viejo", "Movil"] && r.yaEstaban.isEmpty, "importados: \(r)")
        exige(r.perdido == ["Calle": ["Retoques"]] && r.fallos.count == 1 && r.fallos[0].contains("roto"), "lo que se dice: \(r)")
        let l = c.lista()
        exige(l.presets.map { "\($0.grupo)/\($0.nombre)" }.sorted() == ["../../fuera/Eggers", "Importados/Movil", "Pack de calle/Calle", "Pack de calle/Viejo"], "releídos: \(l)")
        let dentro = fm.enumerator(at: c.url, includingPropertiesForKeys: nil)?.compactMap { ($0 as? URL)?.lastPathComponent } ?? []
        let raiz = Set(try fm.contentsOfDirectory(atPath: dir.path))
        exige(dentro.filter { $0.hasSuffix(".xmp") || $0.hasSuffix(".lrtemplate") }.count == 4 && !dentro.contains { $0.hasSuffix("dng") }
              && raiz == ["origen", "Presets", "Movil.dng"], "los ficheros, dentro de la carpeta y sin la foto: \(dentro)")
        let otra = c.importar([origen])
        exige(otra.nuevos.isEmpty && otra.yaEstaban.count == 3 && c.lista().presets.count == 4, "dos veces es una: \(otra)")
        // otro distinto con el mismo nombre y en el mismo grupo no pisa al que hay
        var nuevos: [String] = []
        for v in [40, 41] {
            try xmp("crs:Contrast2012=\"+\(v)\"").write(to: calle)
            nuevos += c.importar([calle]).nuevos
        }
        let calles = c.lista().presets.filter { $0.grupo == CarpetaPresets.sinGrupo && $0.nombre != "Movil" }
        exige(nuevos == ["Calle", "Calle"] && calles.count == 2 && Set(calles.map(\.ajustes)).count == 2, "no se pisan: \(calles)")
        // la vuelta entera: lo exportado y vuelto a importar cambia la foto, y al 0 % no
        let n = try DocumentoRevelado.neutro()
        guard let e = l.presets.first(where: { $0.nombre == "Eggers" }) else { exige(false, "sin Eggers"); return }
        exige(try n.conAjustes(e.ajustes, cantidad: 0) == n, "al 0 %, la foto igual")
        exige(try n.conAjustes(e.ajustes, cantidad: 100) != n, "al 100 %, cambia")
        let deFoto = try PresetEscrito.de(.revelado(try n.conPreset("cl.noritsu", cantidad: 100)), nombre: "x")
        exige(deFoto.noCaben == ["Mezclador de canales"], "lo que no cabe: \(deFoto.noCaben)")
        do { _ = try PresetEscrito.de(.revelado(n), nombre: "x"); exige(false, "un revelado neutro no es un preset") } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
        for (de, a) in [("../x", "-x"), ("a/b:c", "a-b-c"), ("  ", "Preset"), ("...", "Preset"), (".oculto", "oculto"), (String(repeating: "ñ", count: 90), String(repeating: "ñ", count: 60))] {
            exige(CarpetaPresets.nombreDeFichero(de) == a, "«\(de)» → «\(CarpetaPresets.nombreDeFichero(de))»")
        }
    } catch { exige(false, "presets de Lightroom: \(error)") }
}

/// I13.2, D7: el tono y el cuentagotas de la base por la frontera, tal como los decodifica CedarKit (DT033).
func comprobarNegativoAvanzado() {
    seccion("negativo avanzado por la frontera (I13.2, D7): tonos y cuentagotas de la base")
    do {
        let tonos = try TonoNegativo.lista()
        exige(tonos.count == 13 && tonos.first?.id == "linear" && tonos.first?.nombre == "Lineal", "los tonos: \(tonos.prefix(2))")
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("negativo_bn_16.tif").path)
        let neutro = try DocumentoRevelado.neutro()
        let bn = try s.medirNegativo(try neutro.conMaterial("negative_bw"))
        exige(bn.eleccionesNegativo?.tono == "linear" && bn.eleccionesNegativo?.base == nil, "sin elegir: \(String(describing: bn.eleccionesNegativo))")
        exige(neutro.eleccionesNegativo != nil && neutro.eleccionesNegativo?.tono == nil, "un digital no tiene conversión")
        let duro = try bn.conTono("lab_hard")
        exige(duro.eleccionesNegativo?.tono == "lab_hard", "el tono no se guardó")
        exige(try duro.conTono("linear") == bn, "volver al tono del preset no deja el documento como estaba")
        let elegido = try s.elegirBase(bn, x: 0.5, y: 0.5)
        exige(elegido.avanzado && elegido.eleccionesNegativo?.base?.count == 3, "elegir la base: \(String(describing: elegido.eleccionesNegativo))")
        exige(try elegido.sinBaseElegida().eleccionesNegativo?.base == nil, "quitar la base no la quitó")
        for (nombre, f) in [("tono en un digital", { _ = try neutro.conTono("lab_hard") }),
                            ("tono desconocido", { _ = try bn.conTono("lab_extra") }),
                            ("base en un digital", { _ = try s.elegirBase(neutro, x: 0.5, y: 0.5) })] {
            do {
                try f()
                exige(false, "\(nombre) pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(nombre): \(e.tipo)") }
        }
    } catch { exige(false, "negativo avanzado: \(error)") }
}

/// B1: el negativo color por la frontera, tal como lo usa la app: sus listas, medirlo, sus elecciones, «Medir» y el
/// cuentagotas del gris. La conversión la juzga la respuesta conocida del motor (`tests/negativo_color.rs`).
func comprobarNegativoColor() {
    seccion("negativo color por la frontera (B1): listas, medir, película, aspecto, balance, «Medir» y punto gris")
    do {
        let l = try ListasNegativoColor.delMotor()
        exige(l.presets.count == 11 && l.presets.first?.id == "Standard" && l.presets.first?.nombre == "Estándar"
              && l.aspectos.map(\.id) == ["neutral", "lab_warm", "lab_cool", "print", "clean"]
              && l.balances.map(\.id) == ["as_is", "warm", "cool", "tungsten_film"], "las listas: \(l.presets.prefix(2))")
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("negativo_color_16.tif").path)
        let neutro = try DocumentoRevelado.neutro()
        let nc = try s.medirNegativo(try neutro.conMaterial("negative_colour"))
        exige(nc.material == "negative_colour" && nc.json().contains("\"measured\":{"), "medir el negativo color")
        let e = nc.eleccionesNegativo
        exige(e?.preset == "Standard" && e?.aspecto == "neutral" && e?.balance == "as_is" && e?.neutro == true && e?.gris == nil,
              "sin elegir: \(String(describing: e))")
        exige(try neutro.conMaterial("negative_bw").eleccionesNegativo?.preset == nil, "un B/N con elecciones de color")
        // El positivo tiene color (lo que lo separa de un B/N).
        let p3 = CGColorSpace(name: CGColorSpace.displayP3)!
        let px = pixeles16(try s.revelar(nc, ladoMayor: 96, bits: 16), en: p3)
        let separacion = stride(from: 0, to: px.count - 2, by: 3).map { Int(max(px[$0], px[$0 + 1], px[$0 + 2])) - Int(min(px[$0], px[$0 + 1], px[$0 + 2])) }.max() ?? 0
        exige(separacion > 10_000, "el positivo del negativo color no tiene color: \(separacion)/65535")
        let portra = try nc.conEleccionNegativo("preset", "Portra 160").conEleccionNegativo("look", "print").conEleccionNegativo("wb", "warm")
        let ep = portra.eleccionesNegativo
        exige(ep?.preset == "Portra 160" && ep?.aspecto == "print" && ep?.balance == "warm", "las elecciones: \(String(describing: ep))")
        exige(try portra.conEleccionNegativo("preset", "Standard").conEleccionNegativo("look", "neutral").conEleccionNegativo("wb", "as_is") == nc,
              "volver a lo del preset no deja el documento como estaba")
        let gris = try s.elegirGris(nc, x: 0.5, y: 0.5)
        exige(gris.avanzado && gris.eleccionesNegativo?.gris?.count == 3, "el punto gris: \(String(describing: gris.eleccionesNegativo))")
        exige(try gris.sinGrisElegido().eleccionesNegativo?.gris == nil, "quitar el gris no lo quitó")
        let escena = try s.conMedida(neutra: false, nc)
        exige(escena.eleccionesNegativo?.neutro == false && escena != nc, "«Medir: color de la escena» no volvió a medir")
        exige(try s.conMedida(neutra: true, escena) == nc, "volver a «Neutro» no da el documento de antes")
        for (nombre, f) in [("Monochrome en color", { _ = try nc.conEleccionNegativo("preset", "Monochrome") }),
                            ("un aspecto inventado", { _ = try nc.conEleccionNegativo("look", "sepia") }),
                            ("un aspecto en un B/N", { _ = try neutro.conMaterial("negative_bw").conEleccionNegativo("look", "print") }),
                            ("el gris en un digital", { _ = try s.elegirGris(neutro, x: 0.5, y: 0.5) }),
                            ("«Medir» en un digital", { _ = try s.conMedida(neutra: false, neutro) })] {
            do {
                try f()
                exige(false, "\(nombre) pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(nombre): \(e.tipo)") }
        }
    } catch { exige(false, "negativo color: \(error)") }
}

/// 0.6, DT086: el juicio de un negativo y su copia, por CedarKit. El motor lo prueba `tests/tecnico.rs`; aquí, que llegue entero.
func comprobarTecnico() {
    seccion("técnico (DT086): el juicio de un negativo color, su copia y sus errores")
    do {
        let (w, h) = (360, 300)
        let px = (0..<w * h).flatMap { i -> [UInt16] in
            let (x, y) = (i % w, i / w)
            let borde = x < 25 || y < 25 || x >= w - 25 || y >= h - 25
            let d = borde ? 0 : 0.25 + 1.3 * Double(x - 25) / 310 + 0.2 * Double(y % 7) / 7
            // el TIFF va en sRGB: la luz, con su curva
            return zip([0.40, 0.147, 0.062], [0.82, 1, 1.15]).map { base, paso -> UInt16 in
                let luz = base * pow(10, -paso * d)
                return UInt16(65535 * (luz <= 0.0031308 ? 12.92 * luz : 1.055 * pow(luz, 1 / 2.4) - 0.055))
            } + [65535]
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("tecnico-\(UUID().uuidString).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        let neutro = try DocumentoRevelado.neutro()
        let nc = try s.medirNegativo(try neutro.conMaterial("negative_colour"))
        let j = try s.juzgarNegativo(nc)
        exige(j.propone && j.preset, "no propone nada: \(j)")
        exige(j.hallazgos.contains { $0.id == "luz" && $0.arregla && $0.titulo == "Sale clara" && !$0.detalle.isEmpty }, "los hallazgos: \(j.hallazgos)")
        exige(j.lectura.base.count == 3 && abs(j.lectura.base[1] - 0.147) < 0.003, "la base: \(j.lectura.base)")
        exige(j.lectura.foto.count == 4 && j.lectura.foto[0] > 0.05 && j.lectura.foto[2] < 0.95, "dónde está la foto: \(j.lectura.foto)")
        let copia = try s.copiaDeLaboratorio(nc)
        exige(copia != nc, "la copia es el mismo documento")
        let otra = try s.juzgarNegativo(copia)
        exige(!otra.propone && !otra.preset, "la copia se vuelve a corregir: \(otra.hallazgos)")
        exige(try s.copiaDeLaboratorio(copia) == copia, "repetir la copia la cambia")
        for (nombre, f) in [("juzgar un digital", { _ = try s.juzgarNegativo(neutro) }),
                            ("copiar un digital", { _ = try s.copiaDeLaboratorio(neutro) })] {
            do {
                try f()
                exige(false, "\(nombre) pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida && e.mensaje.contains("negativo color"), "\(nombre): \(e)") }
        }
    } catch { exige(false, "técnico: \(error)") }
}

/// 0.5, DT085: buscar y quitar motas por CedarKit. El motor lo prueba `tests/retoque.rs`; aquí, que nada se pierda al pasar.
func comprobarMotas() {
    seccion("motas (DT085): buscar, quitar, un clic, dónde están y borrarlas")
    do {
        let (w, h) = (600, 400)
        let motas = [(x: 150.0, y: 120.0), (x: 430.0, y: 280.0)]
        let px = (0..<w * h).flatMap { i -> [UInt16] in
            let (x, y) = (Double(i % w), Double(i / w))
            let tapa = motas.contains { hypot(x - $0.x, y - $0.y) <= 3 } ? 0.2 : 0
            let d = 0.05 + 0.15 * x / Double(w) + 0.004 * Double(i * 7 % 5) + tapa
            return [0.9, 0.7, 0.55].map { UInt16(65535 * $0 * pow(10, -d)) } + [65535]
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("motas-\(UUID().uuidString).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        let neutro = try DocumentoRevelado.neutro()
        let nc = try s.medirNegativo(try neutro.conMaterial("negative_colour"))
        let vistas = try s.buscarMotas(nc, sensibilidad: 50)
        exige(vistas.count == 2, "se proponen \(vistas.count) y son 2")
        guard vistas.count == 2 else { return }
        for p in motas {
            let cerca = vistas.map { $0.distancia(x: (p.x + 0.5) / 600, y: (p.y + 0.5) / 400, aspecto: 400 / 600) }.min() ?? 1
            exige(cerca * 600 < 1.5, "la de (\(p.x), \(p.y)) está a \(cerca * 600) píxeles")
        }
        let limpio = try s.quitarMotas(nc, vistas)
        let puestos = try s.retoques(limpio)
        // los números van y vuelven por JSON sin perder un bit
        exige(puestos.map(\.puntos) == vistas.map(\.puntos) && puestos.map(\.radio) == vistas.map(\.radio), "los retoques no son las motas quitadas")
        exige(try s.buscarMotas(limpio, sensibilidad: 50).isEmpty, "tras quitarlas se vuelven a proponer")
        let clic = try s.retocar(nc, puntos: [CGPoint(x: vistas[0].vista[0][0], y: vistas[0].vista[0][1])], radio: 0.005)
        exige(try s.retoques(clic).first?.puntos == vistas[0].puntos, "un clic en la mota no puso su retoque")
        let trazo = [CGPoint(x: 0.2, y: 0.8), CGPoint(x: 0.3, y: 0.85), CGPoint(x: 0.4, y: 0.8)]
        let pintado = try s.retoques(try s.retocar(limpio, puntos: trazo, radio: 0.01))
        exige(pintado.count == 3 && pintado[2].vista.count == 3 && abs(pintado[2].radio_vista - 0.01) < 1e-9, "el trazo: \(pintado.last.map { "\($0)" } ?? "-")")
        // la distancia a un trazo, a mano: en el medio de un tramo vertical y más allá de su punta
        let m = Mota(puntos: [], radio: 0, vista: [[0.5, 0.2], [0.5, 0.6]], radio_vista: 0.01, pico: 0, nota: 0)
        exige(abs(m.distancia(x: 0.6, y: 0.4, aspecto: 0.5) - 0.1) < 1e-12 && abs(m.distancia(x: 0.5, y: 0.8, aspecto: 0.5) - 0.1) < 1e-12, "la distancia al trazo")
        exige(try s.retoques(try limpio.sinRetoque(0)).map(\.puntos) == [vistas[1].puntos], "borrar el primero no dejó el segundo")
        exige(try limpio.sinRetoque(nil) == nc, "borrarlos todos no deja el documento de antes")
        for (nombre, f) in [("buscar en un digital", { _ = try s.buscarMotas(neutro, sensibilidad: 50) }),
                            ("borrar uno que no hay", { _ = try limpio.sinRetoque(2) }),
                            ("retocar sin puntos", { _ = try s.retocar(nc, puntos: [], radio: 0.01) })] {
            do {
                try f()
                exige(false, "\(nombre) pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(nombre): \(e.tipo)") }
        }
    } catch { exige(false, "motas: \(error)") }
}

/// T012 (DT104): un blanco y negro en un canal se ve en macOS como en tres, en los cinco espacios y los tres formatos; una foto en
/// color no cambia; y la receta lleva la clave sólo si está puesta.
func comprobarGris() {
    seccion("exportar un blanco y negro en un canal (T012), abierto con ImageIO y ColorSync")
    do {
        func receta(_ formato: String, _ espacio: String, _ gris: Bool) throws -> RecetaExportacion {
            var c = try CamposExportacion(parametros: #"{"format":"\#(formato == "jpeg" ? "jpeg" : "tiff")"}"#)
            if formato == "tiff8" { c.bits = 8 }
            if formato == "jpeg" { c.calidad = 95 }
            (c.espacio, c.gris) = (espacio, gris)
            exige(try CamposExportacion(parametros: c.parametros) == c && c.parametros.contains("grayIfNeutral") == gris, "la receta: \(c.parametros)")
            return RecetaExportacion(nombre: "gris", parametros: c.parametros)
        }
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("negativo_bn_16.tif").path)
        let bn = try DocumentoRevelado.neutro().conMaterial("negative_bw").conPreset("cl.tri-x", cantidad: 100)
        let srgb = CGColorSpace(name: CGColorSpace.sRGB)!
        for formato in ["tiff16", "tiff8", "jpeg"] {
            for espacio in ["srgb", "displayP3", "adobeRgb", "proPhoto", "rec2020"] {
                var imagenes: [CGImage] = [], bytes: [Int] = []
                for gris in [false, true] {
                    let dest = tmp.appendingPathComponent("gris_\(gris).\(formato == "jpeg" ? "jpg" : "tif")")
                    let inf = try s.exportar(bn, a: dest.path, receta: try receta(formato, espacio, gris))
                    exige(inf.profile?.hasPrefix("Gris (") == gris, "\(formato), \(espacio): el informe dice \(inf.profile ?? "-")")
                    bytes.append(inf.bytes)
                    if let i = CGImageSourceCreateWithURL(dest as CFURL, nil).flatMap({ CGImageSourceCreateImageAtIndex($0, 0, nil) }) { imagenes.append(i) }
                }
                guard imagenes.count == 2 else { exige(false, "\(formato), \(espacio): ImageIO no los abre"); continue }
                exige(imagenes.map { $0.colorSpace?.model } == [.rgb, .monochrome] && imagenes[1].bitsPerPixel == (formato == "tiff16" ? 16 : 8), "\(formato), \(espacio): \(imagenes[1])")
                func separan(_ a: CGImage, _ b: CGImage) -> Double {
                    let (tres, uno) = (pixeles16(a, en: srgb), pixeles16(b, en: srgb))
                    return tres.count == uno.count ? Double(zip(tres, uno).map { abs(Int($0) - Int($1)) }.max() ?? .max) / 257 : .infinity
                }
                // Los dos perfiles, con la misma rampa: el mismo número es la misma luz. En 8 bits la foto no sirve de juez: un nivel de
                // redondeo en las sombras de otro espacio son hasta 2,7 de sRGB, también entre dos ficheros de tres canales.
                let rampa = separan(rampaGris(imagenes[0].colorSpace!), rampaGris(imagenes[1].colorSpace!))
                exige(rampa <= 0.01, "\(formato), \(espacio): el mismo número se separa \(rampa) niveles")
                if formato == "tiff16" { exige(separan(imagenes[0], imagenes[1]) <= 1, "\(espacio): en macOS se separan \(separan(imagenes[0], imagenes[1])) niveles") }
                exige(bytes[1] < bytes[0], "\(formato), \(espacio): \(bytes)")
            }
        }
        let color = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path), neutro = try DocumentoRevelado.neutro()
        let iguales = try [false, true].map { g in
            let dest = tmp.appendingPathComponent("color_\(g).tif")
            _ = try color.exportar(neutro, a: dest.path, receta: try receta("tiff16", "original", g))
            return try Data(contentsOf: dest)
        }
        exige(iguales[0] == iguales[1], "la opción cambia una foto en color")
    } catch { exige(false, "gris: \(error)") }
}

func comprobarOpcionesDeSalida() {
    seccion("opciones de salida por la frontera (I13.4, X1–X3): tamaño, enfoque y política de metadatos, releídos con ImageIO")
    do {
        // Los nombres en JSON son los de Lightcraft (los que lee el motor).
        let o = OpcionesSalida(tamaño: TamañoSalida(modo: .dimensiones, valor: 1080, alto: 1350, noAmpliar: false),
                               enfoque: .papelBrillo, cantidad: .alto, metadatos: .todoMenosCamara, quitarUbicacion: true)
        let j = try JSONSerialization.jsonObject(with: JSONEncoder().encode(o)) as? [String: Any] ?? [:]
        let r = j["resize"] as? [String: Any] ?? [:]
        exige(j["sharpen"] as? String == "glossy" && j["sharpenAmount"] as? String == "high"
              && j["metadata"] as? String == "allExceptCamera" && j["removeLocation"] as? Bool == true
              && r["mode"] as? String == "dimensions" && r["height"] as? Int == 1350 && r["dontEnlarge"] as? Bool == false,
              "el JSON de las opciones: \(j)")
        exige(try JSONDecoder().decode(OpcionesSalida.self, from: JSONEncoder().encode(o)) == o, "ida y vuelta de las opciones")

        // El tamaño llega al fichero: la p3 (240 × 160) con el lado largo a 100, 100 × 67.
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        let neutro = try DocumentoRevelado.neutro()
        let dest = tmp.appendingPathComponent("x1.jpg")
        let inf = try s.exportar(neutro, a: dest.path, formato: .jpeg(calidad: 90),
                                 opciones: OpcionesSalida(tamaño: TamañoSalida(modo: .ladoLargo, valor: 100)))
        let img = pixelesImageIO(dest)?.0
        exige(img?.width == 100 && img?.height == 67 && inf.width == 100 && inf.height == 67,
              "lado largo 100: \(img?.width ?? 0)×\(img?.height ?? 0), el informe \(inf.width)×\(inf.height)")

        // El enfoque cambia el fichero y «ninguno» no.
        let sinOp = tmp.appendingPathComponent("x2-sin.tif"), nin = tmp.appendingPathComponent("x2-nin.tif"),
            con = tmp.appendingPathComponent("x2-con.tif")
        _ = try s.exportar(neutro, a: sinOp.path, formato: .tiff16)
        _ = try s.exportar(neutro, a: nin.path, formato: .tiff16, opciones: OpcionesSalida())
        _ = try s.exportar(neutro, a: con.path, formato: .tiff16, opciones: OpcionesSalida(enfoque: .pantalla))
        let (a, b) = (try Data(contentsOf: sinOp), try Data(contentsOf: nin))
        exige(a == b, "las opciones por defecto cambian el fichero")
        exige(pixelesImageIO(con)?.1 != pixelesImageIO(sinOp)?.1, "enfocar para pantalla no cambió los píxeles")

        // La política de metadatos, leída con ImageIO: la marca de la cámara, el copyright y el GPS.
        let m = try SesionMotor(ruta: fixtures.appendingPathComponent("meta_camara.jpg").path)
        func propiedades(_ p: PoliticaMetadatos, quitar: Bool = false) throws -> (marca: Bool, copyright: Bool, gps: Bool) {
            let d = tmp.appendingPathComponent("x3-\(p.rawValue)-\(quitar).jpg")
            _ = try m.exportar(neutro, a: d.path, formato: .jpeg(calidad: 90),
                               opciones: OpcionesSalida(metadatos: p, quitarUbicacion: quitar))
            guard let src = CGImageSourceCreateWithURL(d as CFURL, nil),
                  let pr = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] else { return (false, false, false) }
            let tiff = pr[kCGImagePropertyTIFFDictionary] as? [CFString: Any] ?? [:]
            return (tiff[kCGImagePropertyTIFFMake] != nil, tiff[kCGImagePropertyTIFFCopyright] != nil,
                    pr[kCGImagePropertyGPSDictionary] != nil)
        }
        let todo = try propiedades(.todo), sinCam = try propiedades(.todoMenosCamara), solo = try propiedades(.soloCopyright),
            nada = try propiedades(.nada), sinGPS = try propiedades(.todo, quitar: true)
        exige(todo == (true, true, true), "todo: \(todo)")
        exige(sinCam == (false, true, true), "todo menos la cámara: \(sinCam)")
        exige(solo == (false, true, false), "sólo copyright: \(solo)")
        exige(nada == (false, false, false), "nada: \(nada)")
        exige(sinGPS == (true, true, false), "todo sin la ubicación: \(sinGPS)")
    } catch { exige(false, "opciones de salida: \(error)") }
}

func comprobarRecetasDeExportacion() {
    seccion("recetas de exportación por la frontera (I13.4, X4): las de fábrica, las propias en la biblioteca y exportar con una")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x4.sqlite").path)
        let fabrica = try lib.recetasExportacionDeFabrica()
        exige(fabrica.map(\.nombre) == ["JPEG pequeño", "JPEG grande", "Instagram: publicación", "Instagram: historia o reel",
                                        "Web y portafolio", "Máster a resolución completa"], "las de fábrica: \(fabrica.map(\.nombre))")
        exige(fabrica.allSatisfy(\.deFabrica) && fabrica[2].nombreLightcraft == "Instagram Feed", "de fábrica, con su nombre en Lightcraft")

        let propia = try lib.crearRecetaExportacion("Miniatura", parametros: #"{"format":"jpg","longEdge":100,"colorSpace":"srgb"}"#)
        exige(propia.id != nil && !propia.deFabrica && propia.parametros.contains(#""quality":90"#),
              "la propia vuelve con todo explícito: \(propia.parametros)")
        for (nombre, params) in [("Miniatura", "{}"), ("JPEG pequeño", "{}"), ("Mala", #"{"format":"png"}"#)] {
            do {
                _ = try lib.crearRecetaExportacion(nombre, parametros: params)
                exige(false, "«\(nombre)» \(params) se aceptó")
            } catch {}
        }
        let renombrada = try lib.renombrarRecetaExportacion(propia.id!, a: "Miniatura web")
        let propias = try lib.recetasExportacion()
        exige(renombrada.nombre == "Miniatura web" && renombrada.id == propia.id && renombrada.parametros == propia.parametros
              && propias == [renombrada], "renombrar: \(renombrada)")

        // Exportar con una receta: el tamaño, leído con ImageIO; y los mismos bytes que con sus campos a mano.
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        let neutro = try DocumentoRevelado.neutro()
        let dest = tmp.appendingPathComponent("x4-miniatura.jpg")
        _ = try s.exportar(neutro, a: dest.path, receta: renombrada)
        let img = pixelesImageIO(dest)?.0
        exige(img?.width == 100 && img?.height == 67, "la receta de 100 px: \(img?.width ?? 0)×\(img?.height ?? 0)")
        let conReceta = tmp.appendingPathComponent("x4-feed-receta.jpg"), aMano = tmp.appendingPathComponent("x4-feed-mano.jpg")
        _ = try s.exportar(neutro, a: conReceta.path, receta: fabrica[2])
        _ = try s.exportar(neutro, a: aMano.path, formato: .jpeg(calidad: 85), espacio: .srgb,
                           opciones: OpcionesSalida(tamaño: TamañoSalida(modo: .ladoLargo, valor: 1080, alto: 0), enfoque: .pantalla))
        exige(try Data(contentsOf: conReceta) == Data(contentsOf: aMano), "«Instagram: publicación» no es sus campos a mano")

        // Una receta que el motor no admite: error que lo dice, y sin fichero.
        let mala = RecetaExportacion(nombre: "Mala", parametros: #"{"format":"jpeg","qualty":90}"#)
        exige(!mala.deFabrica && mala.id == nil, "una receta suelta no es de fábrica")
        let destMala = tmp.appendingPathComponent("x4-mala.jpg")
        do {
            _ = try s.exportar(neutro, a: destMala.path, receta: mala)
            exige(false, "una receta con «qualty» exportó")
        } catch let e as CedarError {
            exige(e.codigo == CedarError.Tipo.edicionNoValida.rawValue && e.mensaje.contains("qualty"), "el error: \(e)")
        }
        exige(!FileManager.default.fileExists(atPath: destMala.path), "una receta mala dejó fichero")
        try lib.borrarRecetaExportacion(propia.id!)
        exige(try lib.recetasExportacion().isEmpty, "borrar")
    } catch { exige(false, "recetas de exportación: \(error)") }
}

func comprobarLotes() {
    seccion("exportar por lotes por la frontera (I13.4, X5): cada fichero es su exportación suelta, conflictos, cancelar y fallos")
    do {
        let fm = FileManager.default
        let orig = tmp.appendingPathComponent("x5-orig"), out = tmp.appendingPathComponent("x5-out")
        try? fm.removeItem(at: orig); try? fm.removeItem(at: out)
        try fm.createDirectory(at: orig, withIntermediateDirectories: true)
        let nombres = ["p3_16.tif", "srgb_q90.jpg", "meta_camara.jpg"]
        for n in nombres {
            try fm.copyItem(at: fixtures.appendingPathComponent(n), to: orig.appendingPathComponent(n))
        }
        let antes = try nombres.map { try Data(contentsOf: orig.appendingPathComponent($0)) }
        let neutro = try DocumentoRevelado.neutro()
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x5.sqlite").path)
        let receta = try lib.recetasExportacionDeFabrica()[0]
        let fotos: [(original: String, documento: any DocumentoMotor)] =
            nombres.map { (orig.appendingPathComponent($0).path, neutro as any DocumentoMotor) }

        let progreso = Progreso()
        exige(progreso.hechasYTotal == (0, 0), "el progreso antes de empezar")
        let inf = try exportarLote(fotos, a: out.path, receta: receta, carriles: 3, progreso: progreso)
        exige(progreso.hechasYTotal == (3, 3), "el progreso al acabar: \(progreso.hechasYTotal)")
        exige(inf.entradas.count == 3 && !inf.cancelado && inf.carriles == 3 && inf.pico >= 1 && inf.pico <= 3,
              "el informe: \(inf.carriles) carriles, pico \(inf.pico)")
        for (k, e) in inf.entradas.enumerated() {
            guard case let .exportada(r) = e.resultado else { exige(false, "\(e.original): \(e.resultado)"); continue }
            let s = try SesionMotor(ruta: fotos[k].original)
            let suelta = tmp.appendingPathComponent("x5-suelta-\(k).jpg")
            _ = try s.exportar(neutro, a: suelta.path, receta: receta)
            exige(e.original == fotos[k].original && (r.path as NSString).lastPathComponent == (nombres[k] as NSString).deletingPathExtension + ".jpg",
                  "en orden y con el nombre del original: \(r.path)")
            exige(try Data(contentsOf: URL(fileURLWithPath: r.path)) == Data(contentsOf: suelta), "\(nombres[k]): el del lote no es la suelta")
        }
        // Otra vez a la misma carpeta: numerar, omitir y sobrescribir.
        let numerado = try exportarLote(fotos, a: out.path, receta: receta, conflicto: .numerar)
        exige(numerado.entradas.map { e -> String in
            if case let .exportada(r) = e.resultado { return (r.path as NSString).lastPathComponent }
            return "\(e.resultado)"
        } == ["p3_16-2.jpg", "srgb_q90-2.jpg", "meta_camara-2.jpg"], "numerar: \(numerado.entradas.map(\.resultado))")
        let omitido = try exportarLote(fotos, a: out.path, receta: receta, conflicto: .omitir)
        exige(omitido.entradas.allSatisfy { if case .omitida = $0.resultado { true } else { false } }, "omitir")
        let sobre = try exportarLote(fotos, a: out.path, receta: receta, conflicto: .sobrescribir)
        exige(sobre.entradas.allSatisfy { if case .exportada = $0.resultado { true } else { false } }, "sobrescribir")
        exige(try fm.contentsOfDirectory(atPath: out.path).count == 6, "seis ficheros, sin temporales")

        // Cancelado antes de empezar: nada escrito. Y una foto que falla no para el lote.
        let c = Cancelacion(); c.cancelar()
        let vacia = tmp.appendingPathComponent("x5-cancelado")
        let progresoCancelado = Progreso()
        let cancelado = try exportarLote(fotos, a: vacia.path, receta: receta, carriles: 1, cancelacion: c,
                                         progreso: progresoCancelado)
        exige(cancelado.cancelado && cancelado.entradas.allSatisfy { $0.resultado == .cancelada }, "cancelado")
        // Con un carril no arranca ninguna: pico 0; y el progreso sabe el total sin ninguna hecha.
        exige(cancelado.carriles == 1 && cancelado.pico == 0 && progresoCancelado.hechasYTotal == (0, 3),
              "cancelado: \(cancelado.carriles) carriles, pico \(cancelado.pico), progreso \(progresoCancelado.hechasYTotal)")
        exige((try? fm.contentsOfDirectory(atPath: vacia.path).count) ?? 0 == 0, "cancelado no escribe")
        let conFallo = try exportarLote([(orig.appendingPathComponent("no-existe.tif").path, neutro)] + fotos.prefix(1),
                                        a: tmp.appendingPathComponent("x5-fallo").path, receta: receta)
        if case let .fallida(_, codigo) = conFallo.entradas[0].resultado {
            exige(codigo == CedarError.Tipo.io.rawValue, "el fallo, con su código: \(codigo)")
        } else { exige(false, "un original que no existe: \(conFallo.entradas[0].resultado)") }
        if case .exportada = conFallo.entradas[1].resultado {} else { exige(false, "tras un fallo, el lote sigue") }
        // Nunca sobre un original: a su propia carpeta y sobrescribiendo, srgb_q90.jpg es su original.
        let sobreOriginal = try exportarLote(Array(fotos[1...1]), a: orig.path, receta: receta, conflicto: .sobrescribir)
        if case let .fallida(_, codigo) = sobreOriginal.entradas[0].resultado {
            exige(codigo == CedarError.Tipo.sobrescribiriaOriginal.rawValue, "sobre su original: \(codigo)")
        } else { exige(false, "sobre su original: \(sobreOriginal.entradas[0].resultado)") }
        // Uno que no es del lote, protegido: p3_16.jpg (otro original de la biblioteca) con el nombre que daría p3_16.tif.
        let ajeno = orig.appendingPathComponent("p3_16.jpg")
        try fm.copyItem(at: fixtures.appendingPathComponent("srgb_q90.jpg"), to: ajeno)
        let ajenoAntes = try Data(contentsOf: ajeno)
        let protegido = try exportarLote(Array(fotos[0...0]), a: orig.path, receta: receta, conflicto: .sobrescribir,
                                         proteger: [ajeno.path])
        let ajenoDespues = try Data(contentsOf: ajeno)
        if case let .fallida(_, codigo) = protegido.entradas[0].resultado {
            exige(codigo == CedarError.Tipo.sobrescribiriaOriginal.rawValue && ajenoDespues == ajenoAntes, "protegido: \(codigo)")
        } else { exige(false, "un original protegido: \(protegido.entradas[0].resultado)") }
        exige(try nombres.map { try Data(contentsOf: orig.appendingPathComponent($0)) } == antes, "los originales no cambian")
    } catch { exige(false, "lotes: \(error)") }
}

/// I13.4, X6: los campos que edita la hoja de exportar, de ida y vuelta por la forma completa del motor.
func comprobarCamposDeExportacion() {
    seccion("cómo se exportó la última vez (T025): ida y vuelta por el disco, cada biblioteca lo suyo, y lo que no se entiende se dice")
    do {
        let dir = tmp.appendingPathComponent("última exportación \(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let bib = dir.appendingPathComponent("biblioteca.sqlite").path, otra = dir.appendingPathComponent("otra.sqlite").path
        let fabrica = try BibliotecaMotor(ruta: tmp.appendingPathComponent("t025.sqlite").path).recetasExportacionDeFabrica()
        exige(try UltimaExportacion.leer(biblioteca: bib) == nil, "sin fichero, nunca se exportó")
        var hechas = 0
        for r in fabrica {
            for (junto, carpeta) in [(false, dir.path), (true, dir.path), (true, nil)] as [(Bool, String?)] {
                for conflicto in Conflicto.allCases {
                    var c = try CamposExportacion(receta: r)
                    c.tamano = .init(modo: "longEdge", valor: 1234.5, alto: 0, noAmpliar: false)
                    c.nombre = "{date:%Y}_{name} «ñ»"
                    c.juntoAlOriginal = junto
                    let u = UltimaExportacion(receta: r.nombre, cambiada: true, campos: c, carpeta: carpeta, conflicto: conflicto)
                    try u.guardar(biblioteca: bib)
                    let v = try UltimaExportacion.leer(biblioteca: bib)
                    exige(v == u && v.flatMap { try? CamposExportacion(parametros: $0.parametros) } == c, "ida y vuelta de «\(r.nombre)», \(junto), \(conflicto)")
                    exige(v?.impedimento == nil, "con su carpeta, o junto a los originales, se puede repetir")
                    hechas += 1
                }
            }
        }
        exige(hechas >= 9, "casos: \(hechas)")
        exige(try UltimaExportacion.leer(biblioteca: otra) == nil, "otra biblioteca no ve lo de ésta")
        exige((try FileManager.default.contentsOfDirectory(atPath: dir.path)) == ["biblioteca.ultima_exportacion.json"], "un solo fichero, junto a la biblioteca")
        let campos = try CamposExportacion(receta: fabrica[0])
        var u = UltimaExportacion(receta: "Web", cambiada: false, campos: campos, carpeta: dir.appendingPathComponent("Salidas").path, conflicto: .omitir)
        exige(u.descripcion == "«Web» a «Salidas»", u.descripcion)
        exige(u.impedimento?.contains("Salidas") == true, "sin la carpeta no se repite, y dice cuál: \(u.impedimento ?? "nada")")
        try Data().write(to: dir.appendingPathComponent("Salidas"))
        exige(u.impedimento != nil, "un fichero con ese nombre no es la carpeta")
        u.carpeta = nil
        exige(u.impedimento != nil, "sin carpeta conocida no se repite")
        u.cambiada = true
        u.juntoAlOriginal = true
        exige(u.descripcion == "«Web» con cambios, junto a cada original" && u.impedimento == nil, u.descripcion)
        for roto in ["", "{}", "{\"receta\":\"Web\"", "[]"] {
            try Data(roto.utf8).write(to: UltimaExportacion.fichero(biblioteca: bib))
            var dicho = false
            do { _ = try UltimaExportacion.leer(biblioteca: bib) } catch { dicho = true }
            exige(dicho, "un fichero roto («\(roto)») se dice, no se toma por «nunca»")
        }
        try FileManager.default.removeItem(at: dir)
    } catch { exige(false, "la última exportación: \(error)") }

    seccion("los campos de una receta de exportación (I13.4, X6): ida y vuelta por la forma completa del motor")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x6.sqlite").path)
        let tabla = try JSONSerialization.jsonObject(with: Data(contentsOf: fixtures.appendingPathComponent("oraculo_recetas.json")))
        let casos = ((tabla as? [String: Any])?["casos"] as? [[String: Any]] ?? []).filter { ($0["valida"] as? Bool) == true }
        // Las que Lightcraft da por buenas y el motor también (las demás son las diferencias aprobadas de DT038).
        let parametros = try lib.recetasExportacionDeFabrica().map(\.parametros) + casos.compactMap {
            ($0["params"]).flatMap { try? JSONSerialization.data(withJSONObject: $0, options: [.sortedKeys]) }
                .map { String(decoding: $0, as: UTF8.self) }
        }.filter { (try? completarReceta($0)) != nil }
        // 301 hasta X7; X8 admite 4 que antes eran claves aún no de una receta (`naming`, `subfolder`) y 38 de sus 62 casos
        // nuevos (de los 44 que Lightcraft acepta, 6 llevan una ficha que CedarLabs no sabe llenar, DT042, 1).
        exige(parametros.count == 6 + 343, "los casos: \(parametros.count)")
        var malos: [String] = []
        for p in parametros {
            let c = try CamposExportacion(parametros: p)
            let vuelta = try CamposExportacion(parametros: c.parametros)
            if try completarReceta(c.parametros) != completarReceta(p) || vuelta != c { malos.append(p) }
        }
        exige(malos.isEmpty, "\(malos.count) recetas no vuelven igual: \(malos.prefix(2))")

        // Cada campo editado llega al motor: lo que la hoja cambia es lo que se exporta.
        var c = try CamposExportacion(receta: lib.recetasExportacionDeFabrica()[0])
        exige(c.formato == .jpeg && c.calidad == 85 && c.espacio == "srgb" && c.tamano?.modo == "longEdge" && c.tamano?.valor == 2048
              && c.enfoque == "none" && c.metadatos == "all" && !c.quitarUbicacion && !c.derechos.hay, "la primera de fábrica: \(c)")
        c.formato = .tiff; c.bits = 8; c.espacio = "displayP3"; c.enfoque = "matte"; c.cantidadEnfoque = "high"
        c.metadatos = "copyright"; c.quitarUbicacion = true
        c.tamano = .init(modo: "dimensions", valor: 640, alto: 480, noAmpliar: false)
        let o = try JSONSerialization.jsonObject(with: Data(completarReceta(c.parametros).utf8)) as? [String: Any] ?? [:]
        let r = o["resize"] as? [String: Any] ?? [:]
        exige(o["format"] as? String == "tiff" && (o["bitDepth"] as? NSNumber)?.intValue == 8 && o["colorSpace"] as? String == "displayP3"
              && o["sharpen"] as? String == "matte" && o["sharpenAmount"] as? String == "high" && o["metadata"] as? String == "copyright"
              && o["removeLocation"] as? Bool == true && r["mode"] as? String == "dimensions" && (r["value"] as? NSNumber)?.doubleValue == 640
              && (r["height"] as? NSNumber)?.intValue == 480 && r["dontEnlarge"] as? Bool == false, "los campos editados: \(o)")
        c.tamano = nil
        exige(try CamposExportacion(parametros: c.parametros).tamano == nil, "sin tamaño, el de la foto")
        let conDerechos = try CamposExportacion(parametros: #"{"format":"jpeg","rights":{"copyright":"© CedarLabs","creator":""}}"#)
        let derechosVuelta = try CamposExportacion(parametros: conDerechos.parametros)
        exige(conDerechos.derechos == .init(autor: "", copyright: "© CedarLabs") && derechosVuelta == conDerechos,
              "los derechos, tal cual, también el que se quita: \(conDerechos.derechos)")
        // Escritos en la hoja y leídos del fichero (T025): los cinco.
        let foto = fixtures.appendingPathComponent("srgb_q90.jpg").path
        let neutroDerechos = try DocumentoRevelado.neutro()
        var d = try CamposExportacion(receta: lib.recetasExportacionDeFabrica()[0])
        d.derechos = .init(autor: "Autora Ñandú", copyright: "© 2026 Autora", estado: "copyrighted", condiciones: "Con permiso", enlace: "https://example.org/derechos")
        let salida = tmp.appendingPathComponent("t025-derechos")
        let lote = try exportarLote([(foto, neutroDerechos)], a: salida.path, receta: RecetaExportacion(nombre: "derechos", parametros: d.parametros))
        guard case let .exportada(hecha) = lote.entradas[0].resultado, let fuente = CGImageSourceCreateWithURL(URL(fileURLWithPath: hecha.path) as CFURL, nil),
              let xmp = CGImageSourceCopyMetadataAtIndex(fuente, 0, nil) else {
            exige(false, "los derechos escritos en la hoja: \(lote.entradas[0].resultado)")
            return
        }
        let leido = { (ruta: String) -> String? in CGImageMetadataCopyStringValueWithPath(xmp, nil, ruta as CFString) as String? }
        let leidos: [String?] = ["dc:creator[0]", "dc:rights[x-default]", "xmpRights:Marked", "xmpRights:UsageTerms[x-default]", "xmpRights:WebStatement"].map(leido)
        exige(leidos == ["Autora Ñandú", "© 2026 Autora", "True", "Con permiso", "https://example.org/derechos"], "del fichero: \(leidos)")
        d.metadatos = "none"
        exige((try? completarReceta(d.parametros)) == nil, "sin metadatos no se escriben derechos, y se dice")
        d.derechos = .init()
        exige((try? completarReceta(d.parametros)) != nil, "sin derechos, los metadatos en «Ninguno» valen")
        do {
            _ = try CamposExportacion(parametros: #"{"format":"png"}"#)
            exige(false, "una receta en PNG pasó")
        } catch let e as CedarError { exige(e.tipo == .edicionNoValida, "\(e.tipo)") }
    } catch { exige(false, "campos de exportación: \(error)") }
}

/// I13.4, X8 (DT042): el nombre, el inicio, el destino y la subcarpeta de la hoja llegan al motor y vuelven igual; una
/// ficha que no se puede llenar es un error que lo dice; y por la frontera, un lote con plantilla, carretes y la hora del
/// lote deja los nombres esperados, y «junto al original» va a la carpeta de cada original y nunca sobre él.
func comprobarNombresYDestino() {
    seccion("nombres, subcarpetas y destino (I13.4, X8): los campos de la hoja, y un lote con plantilla por la frontera")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x8.sqlite").path)
        let fabrica = try lib.recetasExportacionDeFabrica()[0]
        var c = try CamposExportacion(receta: fabrica)
        exige(c.nombre == "{name}" && c.inicio == 1 && !c.juntoAlOriginal && c.subcarpeta.isEmpty, "los de siempre: \(c)")
        let sinNombres = try JSONSerialization.jsonObject(with: Data(completarReceta(c.parametros).utf8)) as? [String: Any] ?? [:]
        exige(["naming", "startNumber", "destinationMode", "subfolder"].allSatisfy { sinNombres[$0] == nil },
              "con los de siempre, la receta no los escribe: \(sinNombres.keys.sorted())")
        c.nombre = "{carrete}_{fotograma:2}_{seq:3}"; c.inicio = 5; c.juntoAlOriginal = true; c.subcarpeta = "{date:%Y}/{emulsion}"
        let o = try JSONSerialization.jsonObject(with: Data(completarReceta(c.parametros).utf8)) as? [String: Any] ?? [:]
        exige(o["naming"] as? String == c.nombre && (o["startNumber"] as? NSNumber)?.intValue == 5
              && o["destinationMode"] as? String == "sameAsOriginal" && o["subfolder"] as? String == c.subcarpeta, "editados: \(o)")
        exige(try CamposExportacion(parametros: c.parametros) == c, "vuelven igual")
        for (p, texto) in [(#"{"naming":"{name}_{rating}"}"#, "valoraciones"), (#"{"subfolder":"{album}"}"#, "álbumes"),
                           (#"{"naming":"{nombre}"}"#, "«{nombre}» no es una ficha")] {
            do {
                _ = try completarReceta(p)
                exige(false, "\(p) pasó")
            } catch let e as CedarError { exige(e.tipo == .edicionNoValida && e.mensaje.contains(texto), "\(p): \(e.mensaje)") }
        }

        let fm = FileManager.default
        let orig = tmp.appendingPathComponent("x8-orig"), out = tmp.appendingPathComponent("x8-out")
        try? fm.removeItem(at: orig); try? fm.removeItem(at: out)
        try fm.createDirectory(at: orig, withIntermediateDirectories: true)
        for n in ["p3_16.tif", "srgb_q90.jpg"] {
            try fm.copyItem(at: fixtures.appendingPathComponent(n), to: orig.appendingPathComponent(n))
        }
        let antes = try ["p3_16.tif", "srgb_q90.jpg"].map { try Data(contentsOf: orig.appendingPathComponent($0)) }
        let neutro = try DocumentoRevelado.neutro()
        let fotos: [(original: String, documento: any DocumentoMotor)] =
            ["p3_16.tif", "srgb_q90.jpg"].map { (orig.appendingPathComponent($0).path, neutro as any DocumentoMotor) }
        var plantilla = try CamposExportacion(receta: fabrica)
        plantilla.tamano = .init(modo: "longEdge", valor: 64)
        plantilla.nombre = "{carrete}{fotograma:2}-{name}"; plantilla.subcarpeta = "{hour}/{emulsion}"
        let receta = RecetaExportacion(nombre: "x8", parametros: plantilla.parametros)
        let inf = try exportarLote(fotos, a: out.path, receta: receta,
                                   carretes: [CarreteDeFoto(carrete: "R1", fotograma: 3, emulsion: "HP5"), nil],
                                   hora: "2026-12-18T09:05:00")
        let rutas = inf.entradas.map { e -> String in if case let .exportada(r) = e.resultado { return r.path } else { return "\(e.resultado)" } }
        exige(rutas == [out.appendingPathComponent("0905/HP5/R103-p3_16.jpg").path, out.appendingPathComponent("0905/-srgb_q90.jpg").path],
              "los nombres del lote (sin carrete, las fichas vacías y el guion, como en Lightcraft): \(rutas)")
        var junto = try CamposExportacion(receta: fabrica)
        junto.tamano = .init(modo: "longEdge", valor: 64)
        junto.juntoAlOriginal = true
        let infJunto = try exportarLote(fotos, a: nil, receta: RecetaExportacion(nombre: "junto", parametros: junto.parametros))
        let rutasJunto = infJunto.entradas.map { e -> String in if case let .exportada(r) = e.resultado { return r.path } else { return "\(e.resultado)" } }
        exige(rutasJunto == [orig.appendingPathComponent("p3_16.jpg").path, orig.appendingPathComponent("srgb_q90-2.jpg").path],
              "junto al original, y srgb_q90.jpg (el original) numerado: \(rutasJunto)")
        let sobre = try exportarLote(Array(fotos[1...1]), a: nil, receta: RecetaExportacion(nombre: "junto", parametros: junto.parametros),
                                     conflicto: .sobrescribir)
        if case let .fallida(_, codigo) = sobre.entradas[0].resultado {
            exige(codigo == CedarError.Tipo.sobrescribiriaOriginal.rawValue, "sobre el original: \(codigo)")
        } else { exige(false, "sobrescribir junto al original pasó: \(sobre.entradas[0].resultado)") }
        exige(try ["p3_16.tif", "srgb_q90.jpg"].map { try Data(contentsOf: orig.appendingPathComponent($0)) } == antes,
              "los originales no cambian")
    } catch { exige(false, "nombres y destino: \(error)") }
}

/// X7 (DT041): las recetas de revelado por la frontera. Guardar con grupos (vuelven en el orden de D3), leer el revelado
/// guardado igual, renombrar y borrar; y aplicar una (pegar sus grupos desde lo guardado) da lo mismo que pegar desde la foto
/// de la que se guardó, sobre revelados variados (los presets de fábrica en los cuatro materiales).
func comprobarRecetasDeRevelado() {
    seccion("recetas de revelado por la frontera (I13.4, X7): guardar con grupos, aplicar como pegar, renombrar y borrar")
    do {
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x7.sqlite").path)
        let presets = try Presets.lista().presets
        let materiales = ["digital", "negative_bw", "negative_colour", "positive_colour"]
        let neutro = try DocumentoRevelado.neutro()
        var revelados: [DocumentoRevelado] = []
        for (k, p) in presets.enumerated() {
            revelados.append(try neutro.conMaterial(materiales[k % 4]).conPreset(p.id, cantidad: [100, 60, 180][k % 3]))
        }
        let ids = try GrupoAjustes.lista().map(\.id)
        let juegos: [[String]] = [["color", "light"], ["convertNegative"], ["profile", "treatment", "grain"], ids, ["masks", "crop"]]
        var n = 0
        for (i, src) in revelados.enumerated() {
            let g = juegos[i % juegos.count]
            let r = try lib.crearRecetaRevelado("r\(i)", documento: src, grupos: g)
            exige(r.grupos == ids.filter(g.contains), "receta \(i): grupos \(r.grupos ?? []) frente a \(g)")
            guard case let .proceso2(guardado) = try lib.documentoDeReceta(r.id) else {
                exige(false, "la receta \(i) volvió del proceso 1")
                continue
            }
            exige(guardado == src, "la receta \(i) no vuelve igual de la biblioteca")
            let dst = revelados[(i + 7) % revelados.count]
            let (a, b) = (try dst.pegando(guardado, grupos: r.grupos ?? []), try dst.pegando(src, grupos: g))
            exige(a.documento == b.documento && a.conversionSinPegar == b.conversionSinPegar, "receta \(i), grupos \(g): no da lo mismo que pegar")
            n += 1
        }
        exige(n == presets.count && n >= 41, "sólo \(n) recetas")
        let r0 = try lib.recetasRevelado().first { $0.nombre == "r0" }
        let renombrada = try lib.renombrarRecetaRevelado(r0!.id, a: "Cálida")
        exige(renombrada.nombre == "Cálida" && renombrada.grupos == r0?.grupos && renombrada.id == r0?.id, "renombrar: \(renombrada)")
        for (nombre, grupos) in [("r1", ["light"]), ("Nueva", []), ("Nueva", ["luz"])] {
            do {
                _ = try lib.crearRecetaRevelado(nombre, documento: neutro, grupos: grupos)
                exige(false, "se guardó «\(nombre)» con \(grupos)")
            } catch let e as CedarError { exige(!e.mensaje.isEmpty, "sin mensaje") }
        }
        // T026: ponerla al día sólo cambia el revelado, y las carpetas ordenan los menús.
        let deLuz = try lib.crearRecetaRevelado("De luz", documento: revelados[0], grupos: ["light"])
        _ = try lib.marcarRecetaFavorita(deLuz.id, true)
        let movida = try lib.moverRecetaRevelado(deLuz.id, a: " Playa ")
        let puesta = try lib.cambiarRecetaRevelado(deLuz.id, documento: revelados[1])
        exige(puesta == movida && puesta.carpeta == "Playa" && puesta.favorita && puesta.grupos == ["light"], "al día: \(puesta)")
        exige(try lib.documentoDeReceta(deLuz.id) == .proceso2(revelados[1]), "al día: no guarda el revelado")
        _ = try lib.moverRecetaRevelado(renombrada.id, a: "Bosque 10")
        _ = try lib.moverRecetaRevelado(try lib.recetasRevelado().first { $0.nombre == "r2" }!.id, a: "Bosque 9")
        let orden = RecetaRevelado.porCarpetas(try lib.recetasRevelado())
        exige(orden.map(\.carpeta) == [nil, "Bosque 9", "Bosque 10", "Playa"] && orden.map(\.dentro.count) == [n - 2, 1, 1, 1], "carpetas: \(orden.map(\.carpeta))")
        exige(try lib.moverRecetaRevelado(deLuz.id, a: nil).carpeta == nil && RecetaRevelado.porCarpetas([]).isEmpty, "sacar de la carpeta")
        try lib.borrarRecetaRevelado(deLuz.id)
        try lib.borrarRecetaRevelado(renombrada.id)
        exige(try lib.recetasRevelado().count == n - 1, "borrar")
    } catch { exige(false, "recetas de revelado: \(error)") }
}

func comprobarCantidadYFavoritas() {
    seccion("recetas con cantidad y favoritas por la frontera (I13.4, X9): 100 % = pegar, 0 % = la foto, de ida y vuelta")
    do {
        let presets = try Presets.lista().presets
        let neutro = try DocumentoRevelado.neutro()
        let ids = try GrupoAjustes.lista().map(\.id)
        let juegos: [[String]] = [["color", "light"], ["negative", "light"], ["profile", "treatment", "grain"], ids, ["masks", "crop"]]
        var (n, conLuz) = (0, 0)
        for (k, p) in presets.enumerated() {
            let src = try neutro.conMaterial(["digital", "negative_bw"][k % 2]).conPreset(p.id, cantidad: 150)
            let dst = try neutro.conPreset(presets[(k + 5) % presets.count].id, cantidad: 80)
            let g = juegos[k % juegos.count]
            let (al100, pegado) = (try dst.pegando(src, grupos: g, cantidad: 100), try dst.pegando(src, grupos: g))
            exige(al100.documento == pegado.documento && al100.conversionSinPegar == pegado.conversionSinPegar, "\(p.id), \(g): al 100 % no es pegar")
            let al0 = try dst.pegando(src, grupos: g, cantidad: 0)
            exige(al0.documento == dst && !al0.conversionSinPegar, "\(p.id), \(g): al 0 % cambió la foto")
            let medio = try dst.pegando(src, grupos: g, cantidad: 40)
            // Si la luz de los dos es la misma (dos presets que no la tocan), no hay nada que graduar.
            if g.contains("light"), try dst.pegando(src, grupos: ["light"]).documento != dst {
                exige(medio.documento != dst, "\(p.id), \(g): al 40 % no cambió nada")
                conLuz += 1
            }
            n += 1
        }
        exige(n == presets.count && n >= 41 && conLuz >= 25, "sólo \(n) casos, \(conLuz) con luz que graduar")
        for c in [-1.0, 200.5] {
            do {
                _ = try neutro.pegando(neutro, grupos: ["light"], cantidad: c)
                exige(false, "se aceptó la cantidad \(c)")
            } catch let e as CedarError { exige(e.mensaje.contains("de 0 a 200"), "cantidad \(c): «\(e.mensaje)»") }
        }
        let lib = try BibliotecaMotor(ruta: tmp.appendingPathComponent("x9.sqlite").path)
        let a = try lib.crearRecetaRevelado("A", documento: neutro, grupos: ["light"])
        exige(!a.favorita, "una receta nueva sale favorita")
        exige(try lib.marcarRecetaFavorita(a.id, true).favorita && lib.recetasRevelado().first?.favorita == true, "marcar la receta")
        exige(!(try lib.marcarRecetaFavorita(a.id, false).favorita), "desmarcar la receta")
        let (p0, p3) = (presets[0].id, presets[3].id)
        exige(try lib.presetsFavoritos().isEmpty, "una biblioteca nueva con presets favoritos")
        _ = try lib.marcarPresetFavorito(p3, true)
        exige(try lib.marcarPresetFavorito(p0, true) == [p0, p3], "los presets favoritos, en el orden de la lista")
        exige(try lib.marcarPresetFavorito(p3, false) == [p0] && lib.presetsFavoritos() == [p0], "desmarcar un preset")
        do {
            _ = try lib.marcarPresetFavorito("lc.no-existe", true)
            exige(false, "se marcó un preset que no existe")
        } catch let e as CedarError { exige(e.mensaje.contains("lc.no-existe"), "«\(e.mensaje)»") }
    } catch { exige(false, "cantidad y favoritas: \(error)") }
}

func comprobarRecorte() {
    seccion("el recorte por la frontera (I13.5, G1): recortar cambia el documento; cuatro giros y dos volteos lo dejan igual")
    do {
        let neutro = try DocumentoRevelado.neutro()
        let recortado = try neutro.recortando("crop.set", #"{"rect": [0.1, 0.2, 0.6, 0.7]}"#, ancho: 3000, alto: 2000)
        exige(recortado != neutro, "crop.set no cambió el documento")
        var d = neutro
        for _ in 0..<4 { d = try d.recortando("photo.rotateRight", ancho: 3000, alto: 2000) }
        exige(d == neutro, "cuatro cuartos de vuelta no dejan la foto como estaba")
        d = try neutro.recortando("photo.flipHorizontal", ancho: 3000, alto: 2000)
        exige(d != neutro, "voltear no cambió nada")
        exige(try d.recortando("photo.flipHorizontal", ancho: 3000, alto: 2000) == neutro, "dos volteos no deshacen")
        // T074: voltear y girar a la derecha es girar a la izquierda y voltear, y no girar a la derecha y voltear.
        let alReves = try neutro.recortando("photo.rotateLeft", ancho: 3000, alto: 2000).recortando("photo.flipHorizontal", ancho: 3000, alto: 2000)
        exige(try d.recortando("photo.rotateRight", ancho: 3000, alto: 2000) == alReves, "con la foto volteada, girar a la derecha gira a la izquierda")
        for (o, p) in [("crop.nada", "{}"), ("crop.set", #"{"rect": [0.1]}"#)] {
            do {
                _ = try neutro.recortando(o, p, ancho: 3000, alto: 2000)
                exige(false, "se aceptó \(o) \(p)")
            } catch let e as CedarError { exige(e.mensaje.contains(o), "\(o): «\(e.mensaje)»") }
        }
        let p = try ProporcionRecorte.lista()
        exige(p.map(\.id) == ["free", "original", "1x1", "4x5", "8.5x11", "5x7", "2x3", "4x3", "16x9", "16x10",
                              "13x18", "210x297", "1.19x1", "11x8", "1.66x1", "1.85x1", "2.39x1", "65x24"], "proporciones: \(p.map(\.id))")
        exige(p.filter { $0.grupo.isEmpty }.map(\.id) == ["free", "original"] && Set(p.map(\.grupo)).count == 3, "grupos: \(p.map(\.grupo))")
    } catch { exige(false, "el recorte: \(error)") }
}

/// T069, M2: las máscaras por la frontera, como las usa el inspector.
func comprobarMascaras() {
    seccion("las máscaras (T069): crear, ajustar la elegida, duplicar y borrar; los nombres libres y los deslizadores por material")
    do {
        let neutro = try DocumentoRevelado.neutro()
        exige(try neutro.mascaras().isEmpty, "un documento nuevo trae máscaras")
        var (d, e) = try neutro.enmascarando("mask.add", #"{"kind": "linear", "name": "Lineal 1"}"#, elegida: nil, ancho: 3000, alto: 2000)
        let una = e
        (d, e) = try d.enmascarando("mask.add", #"{"kind": "radial", "name": "Radial 1"}"#, elegida: e, ancho: 3000, alto: 2000)
        let dos = try d.mascaras()
        exige(dos.map(\.nombre) == ["Lineal 1", "Radial 1"] && una != nil && e != una, "dos máscaras: \(dos)")
        let c = try Mascara.controles(material: "digital")
        for (i, x) in c.enumerated() {
            let v = i.isMultiple(of: 2) ? x.max : x.min + (x.max - x.min) / 4
            // el deslizador pasa por aquí al arrastrarlo: sin conversión, el valor es el mismo
            let (ida, vuelta) = (try? x.delDocumento(v), try? x.enseñado(v))
            exige(ida == v && vuelta == v, "\(x.id): \(v) se convierte en \(String(describing: ida)) y \(String(describing: vuelta))")
            let f = try d.fijandoEnMascara(x.id, v, mascara: una!, ancho: 3000, alto: 2000)
            let m = try f.mascaras()
            exige(m[0].ajustes[x.id] == v, "\(x.id): pedí \(v) y guarda \(String(describing: m[0].ajustes[x.id]))")
            exige(m[1] == dos[1], "\(x.id) de la primera cambió la segunda")
            exige(m[0].fila == dos[0].fila, "\(x.id): la fila cambia con un ajuste")
            exige(try f.fijandoEnMascara(x.id, x.defecto, mascara: una!, ancho: 3000, alto: 2000) == d, "\(x.id): volver a su valor no deja el documento de antes")
        }
        exige(Set(c.map(\.id)).count == 18 && c.allSatisfy { $0.id.hasPrefix(Mascara.prefijo) && $0.escala == "directa" }, "deslizadores: \(c.map(\.id))")
        exige(try Mascara.controles(material: "negative_bw").count == 15, "en un negativo B/N sobran la saturación, el tono y las franjas")
        exige(Mascara.nombreLibre("Lineal", entre: dos) == "Lineal 2" && Mascara.nombreLibre("Pincel", entre: dos) == "Pincel 1", "nombres libres")
        let (sin, ninguna) = try d.enmascarando("mask.deleteAll", elegida: e, ancho: 3000, alto: 2000)
        exige(sin == neutro && ninguna == nil, "borrarlas todas no deja el documento de antes")
        for (o, p) in [("mask.nada", "{}"), ("mask.adjust", "{}"), ("mask.add", #"{"kind": "sky"}"#)] {
            do {
                _ = try d.enmascarando(o, p, elegida: e, ancho: 3000, alto: 2000)
                exige(false, "se aceptó \(o) \(p)")
            } catch let x as CedarError { exige(x.mensaje.contains(o), "\(o): «\(x.mensaje)»") }
        }
    } catch { exige(false, "las máscaras: \(error)") }
}

/// T069, M3: lo que se dibuja de las máscaras, lo que coge un clic y lo que hace un arrastre, por la frontera.
func comprobarManosDeMascaras() {
    seccion("las manos sobre las máscaras (T069): dibujar, coger y arrastrar en la vista")
    do {
        let (w, h) = (3000, 2000)
        let lienzo = CGSize(width: 1500, height: 1000)
        let neutro = try DocumentoRevelado.neutro()
        exige(try neutro.vistaMascaras(ancho: w, alto: h).isEmpty, "sin máscaras se dibuja algo")
        func cerca(_ a: CGPoint?, _ x: Double, _ y: Double) -> Bool { a.map { abs($0.x - x) < 1e-6 && abs($0.y - y) < 1e-6 } ?? false }
        let (d, e) = try neutro.arrastrandoMascara(.dibujar(clase: "radial", nombre: "Radial 1"), desde: CGPoint(x: 0.5, y: 0.5),
                                                   hasta: CGPoint(x: 0.6, y: 0.59), mayusculas: true, elegida: nil, ancho: w, alto: h)
        guard let id = e, let v = try d.vistaMascaras(ancho: w, alto: h).first, let p = v.partes.first else { exige(false, "no se dibujó"); return }
        exige(try d.mascaras().map(\.nombre) == ["Radial 1"] && v.id == id && p.lineas.count == 1, "\(v)")
        exige(cerca(p.asa(0), 0.5, 0.5) && cerca(p.asa(1), 0.6, 0.5) && cerca(p.asa(4), 0.5, 0.35) && cerca(p.asa(5), 0.68, 0.5), "⇧, un círculo: \(p.asas)")
        let lado = try d.agarreMascara(en: CGPoint(x: 0.605, y: 0.5), lienzo: lienzo, tolerancia: 10, elegida: id, ancho: w, alto: h)
        exige(lado == AgarreMascara(mascara: id, parte: 0, asa: 1), "a 7,5 px del lado: \(String(describing: lado))")
        exige(try d.agarreMascara(en: CGPoint(x: 0.605, y: 0.5), lienzo: lienzo, tolerancia: 5, elegida: id, ancho: w, alto: h) == nil, "con 5 px de tolerancia también se coge")
        exige(try d.agarreMascara(en: CGPoint(x: 0.6, y: 0.5), lienzo: lienzo, tolerancia: 10, elegida: nil, ancho: w, alto: h) == nil, "se coge el lado de una sin elegir")
        if let lado {
            let desde = CGPoint(x: 0.6, y: 0.5), hasta = CGPoint(x: 0.7, y: 0.5)
            let (suelto, _) = try d.arrastrandoMascara(.agarre(lado), desde: desde, hasta: hasta, elegida: id, ancho: w, alto: h)
            let (junto, sigue) = try d.arrastrandoMascara(.agarre(lado), desde: desde, hasta: hasta, alt: true, elegida: id, ancho: w, alto: h)
            let (a, b) = (try suelto.vistaMascaras(ancho: w, alto: h)[0].partes[0], try junto.vistaMascaras(ancho: w, alto: h)[0].partes[0])
            exige(cerca(a.asa(1), 0.7, 0.5) && cerca(a.asa(4), 0.5, 0.35), "un lado: \(a.asas)")
            exige(cerca(b.asa(1), 0.7, 0.5) && cerca(b.asa(4), 0.5, 0.2) && sigue == id, "⌥, los dos: \(b.asas)")
        }
        // Las flechas: Tab recorre las que se ven, parte a parte; un paso es un 0,1 % del lado largo; y un círculo se puede ovalar.
        let (dosPartes, _) = try d.arrastrandoMascara(.dibujar(clase: "linear", nombre: "", op: "add"), desde: CGPoint(x: 0.2, y: 0.5), hasta: CGPoint(x: 1.2, y: 0.5),
                                                      elegida: id, ancho: w, alto: h)
        if let u = try dosPartes.vistaMascaras(ancho: w, alto: h).first {
            var orden: [String] = [], a = AgarreMascara(mascara: id, parte: 0, asa: 0)
            while orden.count < 12 {
                orden.append("\(a.parte).\(a.asa)")
                guard let s = u.asaSiguiente(de: a, atras: false) else { break }
                exige(u.asaSiguiente(de: s, atras: true) == a, "⇧Tab desde \(s) no vuelve a \(a)")
                a = s
            }
            exige(orden == ["0.0", "0.1", "0.2", "0.3", "0.4", "0.5", "1.0", "1.1"], "Tab recorre \(orden), con el final del lineal fuera de la foto")
            exige(u.asaSiguiente(de: AgarreMascara(mascara: id, parte: 1, asa: 2), atras: false)?.asa == 0 && u.sitio(AgarreMascara(mascara: id, parte: 1, asa: 1)) != nil
                    && u.sitio(AgarreMascara(mascara: id + 1, parte: 1, asa: 1)) == nil && u.sitio(AgarreMascara(mascara: id, parte: 2, asa: 0)) == nil, "el sitio de un asa")
        } else { exige(false, "sin la máscara de dos partes") }
        for (tam, paso) in [(CGSize(width: 3000, height: 2000), CGVector(dx: 0.001, dy: -0.0015)), (CGSize(width: 1000, height: 4000), CGVector(dx: 0.004, dy: -0.001))] {
            let q = VistaMascara.paso(dx: 1, dy: -1, en: tam)
            exige(abs(q.dx - paso.dx) < 1e-15 && abs(q.dy - paso.dy) < 1e-15, "un paso en \(tam): \(q)")
        }
        let (circulo, _) = try neutro.arrastrandoMascara(.dibujar(clase: "radial", nombre: "Círculo"), desde: CGPoint(x: 0.5, y: 0.5), hasta: CGPoint(x: 0.6, y: 0.65),
                                                         elegida: nil, ancho: w, alto: h)
        if let r = try circulo.vistaMascaras(ancho: w, alto: h).first?.partes.first, let x = r.asa(1), let y = r.asa(2) {
            exige(abs(abs(x.x - 0.5) * Double(w) - abs(y.y - 0.5) * Double(h)) < 1, "no es un círculo: \(r.asas)")
            for (fino, medio) in [(true, 0.0005), (false, 0.0)] {
                let (e, _) = try circulo.arrastrandoMascara(.agarre(AgarreMascara(mascara: id, parte: 0, asa: 1)), desde: x, hasta: CGPoint(x: x.x + 0.001, y: x.y),
                                                            fino: fino, elegida: id, ancho: w, alto: h)
                let p = try e.vistaMascaras(ancho: w, alto: h)[0].partes[0], ancho = abs(p.asa(1)!.x - p.asa(3)!.x), alto = abs(p.asa(2)!.y - p.asa(4)!.y)
                let ovalo = (ancho * Double(w) - alto * Double(h)) / Double(w)
                exige(fino ? ovalo > medio : abs(ovalo) < 1e-6, "un paso \(fino ? "de flecha" : "del ratón") en un círculo lo deja \(ancho) × \(alto)")
            }
        } else { exige(false, "sin el círculo") }
        do {
            _ = try d.arrastrandoMascara(.agarre(AgarreMascara(mascara: id, parte: 3, asa: 0)), desde: .zero, hasta: .zero, elegida: id, ancho: w, alto: h)
            exige(false, "se arrastró una parte que no existe")
        } catch let x as CedarError { exige(x.mensaje.contains("parte"), "«\(x.mensaje)»") }
    } catch { exige(false, "las manos de las máscaras: \(error)") }
}

/// T069, M4: el pincel de las máscaras.
func comprobarPincel() {
    seccion("el pincel de las máscaras (T069): un trazo, borrar, unir y juntar partes")
    do {
        let (w, h) = (3000, 2000)
        var x = Pincel()
        exige(Pincel.controles.map(\.defecto) == [16, 50, 60, 100] && x.radio == 0.04 && x.duro == 0.5, "de partida, los de Lightcraft: \(x)")
        exige(Pincel.controles.allSatisfy { $0.id.hasPrefix(Pincel.prefijo) && x.valores[$0.id] == $0.defecto && $0.cuantizar(33.4) == 33 }, "los deslizadores")
        let neutro = try DocumentoRevelado.neutro()
        exige(try neutro.radioPincel(ancho: w, alto: h) == 1, "apaisada y entera, el lado largo es el ancho")
        exige(try neutro.radioPincel(ancho: h, alto: w) == 1.5, "vertical, el lado largo es vez y media el ancho")
        /// Los trazos de la última parte de la primera máscara.
        func trazos(_ d: DocumentoRevelado) throws -> [[String: Any]] {
            let j = try JSONSerialization.jsonObject(with: Data(d.json().utf8)) as? [String: Any]
            let m = ((j?["develop"] as? [String: Any])?["masks"] as? [[String: Any]])?.first
            return ((m?["components"] as? [[String: Any]])?.last?["shape"] as? [String: Any])?["strokes"] as? [[String: Any]] ?? []
        }
        let recta = [CGPoint(x: 0.25, y: 0.5), CGPoint(x: 0.26, y: 0.5)]
        x.valores[Pincel.prefijo + "flujo"] = 80
        let (d, id) = try neutro.pintandoMascara(recta, con: x, borra: false, nombre: "Pincel 1", elegida: nil, ancho: w, alto: h)
        let t = try trazos(d).first
        exige(try d.mascaras().map(\.nombre) == ["Pincel 1"] && id == 1, "una máscara nueva, elegida")
        exige(["size": 0.04, "feather": 50, "flow": 80, "density": 100].allSatisfy { t?[$0.key] as? Double == $0.value } && t?["erase"] as? Bool != true, "el trazo: \(t ?? [:])")
        exige((t?["points"] as? [[String: Double]])?.last == ["x": 0.26, "y": 0.5], "sus puntos: \(t?["points"] ?? "-")")
        let (e, _) = try d.pintandoMascara([CGPoint(x: 0.5, y: 0.7)], con: x, borra: true, une: true, nombre: "otra", elegida: id, ancho: w, alto: h)
        let u = try trazos(e)
        exige(try e.mascaras().count == 1 && u.count == 2 && u.last?["erase"] as? Bool == true, "borrar en la misma")
        exige((u.last?["points"] as? [[String: Double]])?.first == ["x": 0.26, "y": 0.5], "⇧ sale del final del anterior")
        let (f, sigue) = try e.pintandoMascara(recta, con: x, borra: false, nombre: "otra", op: "subtract", elegida: id, ancho: w, alto: h)
        exige(try f.mascaras().first?.partes.map { "\($0.clase) \($0.operacion)" } == ["brush add", "brush subtract"] && sigue == id, "otra parte, que resta")
        let (g, _) = try f.arrastrandoMascara(.dibujar(clase: "linear", nombre: "no", op: "intersect"), desde: recta[0], hasta: CGPoint(x: 0.5, y: 0.5), elegida: id, ancho: w, alto: h)
        exige(try g.mascaras().map { $0.partes.map(\.operacion) } == [["add", "subtract", "intersect"]], "y un degradado que cruza")
        do { _ = try d.pintandoMascara([], con: x, borra: false, nombre: "", elegida: id, ancho: w, alto: h); exige(false, "un trazo sin puntos") } catch is CedarError {}
    } catch { exige(false, "el pincel: \(error)") }
}

/// T069, M5: los rangos de luminancia y de color.
func comprobarRangos() {
    seccion("los rangos de las máscaras (T069): el cuentagotas, los valores aparte de los ajustes y los deslizadores")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        let neutro = try DocumentoRevelado.neutro()
        let (d, id) = try s.elegirRango(neutro, en: CGPoint(x: 0.2, y: 0.8), clase: "colorRange", parte: nil, op: nil, nombre: "Color 1", suma: false, elegida: nil)
        guard let id, let m = try d.mascaras().first else { exige(false, "sin máscara"); return }
        exige(m.nombre == "Color 1" && m.partes.map(\.clase) == ["colorRange"] && m.partes[0].rango?.amplitud == 50 && m.partes[0].rango?.muestras == 1, "\(m)")
        exige(m.ajustes.values.allSatisfy { $0 == 0 } && m.valores.count == m.ajustes.count + 1, "un rango no es un ajuste: \(m.valores)")
        let (e, _) = try s.elegirRango(d, en: CGPoint(x: 0.8, y: 0.2), clase: "colorRange", parte: 0, op: nil, nombre: "no", suma: true, elegida: id)
        exige(try e.mascaras().map { $0.partes[0].rango?.muestras } == [2], "⇧ añade otro")
        let (f, sigue) = try s.elegirRango(e, en: CGPoint(x: 0.5, y: 0.5), clase: "luminanceRange", parte: nil, op: "subtract", nombre: "no", suma: false, elegida: id)
        guard let dos = try f.mascaras().first, dos.partes.count == 2 else { exige(false, "no hay otra parte"); return }
        exige(sigue == id && dos.partes[1].operacion == "subtract", "otra parte, que resta")
        for (k, p) in dos.partes.enumerated() {
            for c in Mascara.controlesRango(p.clase, parte: k) {
                let v = c.id.hasSuffix("desde") ? 12.0 : c.id.hasSuffix("hasta") ? 97 : 33
                let g = try f.fijandoEnMascara(c.id, v, mascara: id, ancho: 60, alto: 40).mascaras()[0]
                exige(abs((g.valores[c.id] ?? -1) - v) < 1e-9, "\(c.id): pedí \(v) y guarda \(String(describing: g.valores[c.id]))")
                exige(g.valores.filter { $0.key != c.id } == dos.valores.filter { $0.key != c.id }, "\(c.id) movió otro")
                exige(g.fila == dos.fila, "\(c.id): la fila cambia al moverlo")
            }
        }
        // los de partida son los de una máscara recién puesta
        let puesta = try neutro.enmascarando("mask.add", #"{"kind": "luminanceRange"}"#, elegida: nil, ancho: 60, alto: 40).documento.mascaras()[0]
        exige(Mascara.controlesRango("luminanceRange", parte: 0).allSatisfy { puesta.valores[$0.id] == $0.defecto }, "de partida: \(puesta.valores)")
        exige(Mascara.controlesRango("linear", parte: 0).isEmpty, "un degradado no es un rango")
        for malo in ["mascara.rango.0", "mascara.rango.x.desde", "mascara.rango.9.desde", "mascara.rango.0.desde"] {
            do { _ = try f.fijandoEnMascara(malo, 1, mascara: id, ancho: 60, alto: 40); exige(false, "se aceptó \(malo)") } catch is CedarError {}
        }
    } catch { exige(false, "los rangos: \(error)") }
}

/// T030: la proporción elegida en otra foto, como recuadro de partida en una sin recortar.
func comprobarProporcionRecordada() {
    seccion("la proporción recordada al recortar (T030): el recuadro de partida")
    do {
        let neutro = try DocumentoRevelado.neutro()
        // 6.000 × 4.000 a 1,19 : 1: todo el alto y 4.760 de ancho, centrado. En una vertical, 1 : 1,19.
        for (w, h, esperado) in [(6000, 4000, [4760.0, 4000]), (4000, 6000, [4000, 4760])] {
            guard let s = try neutro.sugiriendo(.medida([1.19, 1]), ancho: w, alto: h) else { exige(false, "\(w) × \(h): sin recuadro"); continue }
            let v = try s.vistaRecorte(ancho: w, alto: h)
            exige(abs(v.recortado[0] - esperado[0]) < 1e-6 && abs(v.recortado[1] - esperado[1]) < 1e-6, "\(w) × \(h): \(v.recortado)")
            exige(abs(v.rect[0] + v.rect[2] - 1) < 1e-12 && abs(v.rect[1] + v.rect[3] - 1) < 1e-12 && v.proporcion != nil, "centrado y bloqueado: \(v.rect)")
        }
        // «Original» es la forma de cada foto, no la de aquella en la que se eligió: entera, y bloqueada.
        let o = try neutro.sugiriendo(.original, ancho: 4000, alto: 3000)?.vistaRecorte(ancho: 4000, alto: 3000)
        exige(o?.rect == [0, 0, 1, 1] && o?.proporcion.map { Double($0[0]) / Double($0[1]) } == 4.0 / 3, "original: \(String(describing: o))")
        // La que se recuerda de un documento, y lo que no toca: una foto ya recortada, girada, bloqueada o restringida.
        let puesta = try neutro.recortando("crop.aspect", #"{"aspect": "65x24"}"#, ancho: 6000, alto: 4000)
        exige(try puesta.vistaRecorte(ancho: 6000, alto: 4000).recordada == .medida([65, 24]), "65 × 24")
        exige(try neutro.vistaRecorte(ancho: 6000, alto: 4000).recordada == nil, "libre no se recuerda")
        for (orden, p) in [("crop.set", #"{"rect": [0.1, 0, 1, 1]}"#), ("crop.straighten", #"{"angle": 1}"#), ("crop.aspect", #"{"aspect": "original"}"#),
                           ("develop.merge", #"{"settings": {"geometry": {"constrain_crop": true}}}"#)] {
            let d = try neutro.recortando(orden, p, ancho: 6000, alto: 4000)
            exige(try d.sugiriendo(.medida([1, 1]), ancho: 6000, alto: 4000) == nil, "\(orden) \(p): tocada, y se le sugiere un recuadro")
        }
        let girada = try neutro.recortando("photo.rotateRight", ancho: 6000, alto: 4000)
        let g = try girada.sugiriendo(.medida([1.19, 1]), ancho: 6000, alto: 4000)?.vistaRecorte(ancho: 6000, alto: 4000)
        exige(g.map { abs($0.recortado[1] - 4760) < 1e-6 } == true, "la foto girada a vertical sigue sin recortar: \(String(describing: g?.recortado))")
    } catch { exige(false, "\(error)") }
}

/// T030: las asas del recorte con el teclado. Lo esperado, contado aquí o por el motor.
func comprobarAsasConTeclado() {
    seccion("las asas del recorte con el teclado (T030)")
    var g = SystemRandomNumberGenerator()
    do {
        let neutro = try DocumentoRevelado.neutro()
        // El orden de Tab, visto en pantalla: el recorte entero y, desde la esquina de arriba a la izquierda, en el sentido del reloj.
        let recto = try neutro.recortando("crop.set", #"{"rect": [0.3, 0.3, 0.6, 0.65]}"#, ancho: 3000, alto: 2000)
        let espejo = try recto.recortando("photo.flipHorizontal", ancho: 3000, alto: 2000)
        let vr = try recto.vistaRecorte(ancho: 3000, alto: 2000), ve = try espejo.vistaRecorte(ancho: 3000, alto: 2000)
        exige(vr.ordenAsas == [8, 0, 4, 1, 5, 2, 6, 3, 7], "el orden de Tab: \(vr.ordenAsas)")
        exige(ve.ordenAsas == [8, 1, 4, 0, 7, 3, 6, 2, 5], "el de una foto volteada: \(ve.ordenAsas)")
        exige(vr.asaSiguiente(de: nil) == 8 && vr.asaSiguiente(de: nil, atras: true) == 7, "la primera con Tab es el recorte entero, y con ⇧Tab, la última")
        exige(vr.asaSiguiente(de: 8) == 0 && vr.asaSiguiente(de: 7) == 8 && vr.asaSiguiente(de: 8, atras: true) == 7, "las vueltas")
        // El paso: un 0,1 % del lado largo, igual en píxeles a lo ancho y a lo alto (3 px en una foto de 3.000).
        let derecha = vr.pasoAsa(2, dx: 1, dy: 0), abajo = vr.pasoAsa(8, dx: 0, dy: -10)
        exige(abs(derecha.dx * 3000 - 3) < 1e-9 && derecha.dy == 0 && abs(abajo.dy * 2000 + 30) < 1e-9 && abajo.dx == 0, "el paso: \(derecha) y \(abajo)")
        // Con recortes al azar: Tab da la vuelta en el sentido del reloj, y el asa va hacia donde apunta la flecha: una esquina libre y el
        // recorte entero, el paso justo; con candado, el paso por la diagonal; un lado, lo que le toque. Si topa con la foto, no se juzga.
        var mal: [String] = [], probadas = 0, conCandado = 0, topan = 0, alReves = 0
        for n in 0..<120 {
            let x0 = Double.random(in: 0.1...0.45, using: &g), y0 = Double.random(in: 0.1...0.45, using: &g)
            var d = try neutro.recortando("crop.set", "{\"rect\": [\(x0), \(y0), \(x0 + .random(in: 0.15...0.4, using: &g)), \(y0 + .random(in: 0.15...0.4, using: &g))]}", ancho: 3000, alto: 2000)
            if n % 3 > 0 { d = try d.recortando("crop.straighten", "{\"angle\": \(Double.random(in: -44...44, using: &g))}", ancho: 3000, alto: 2000) }
            if n % 2 == 0 { d = try d.recortando("crop.aspect", #"{"aspect": "toggle"}"#, ancho: 3000, alto: 2000) }
            for o in ["photo.flipHorizontal", "photo.flipVertical", "photo.rotateRight"] where Bool.random(using: &g) { d = try d.recortando(o, ancho: 3000, alto: 2000) }
            let v = try d.vistaRecorte(ancho: 3000, alto: 2000), tam = CGSize(width: v.tamano[0], height: v.tamano[1])
            let c = v.centro(en: tam), vuelta = v.ordenAsas.dropFirst().map { v.asas(en: tam)[$0] }
            let giros = vuelta.indices.map { i in
                let a = vuelta[i], b = vuelta[(i + 1) % 8]
                return (a.x - c.x) * (b.y - c.y) - (a.y - c.y) * (b.x - c.x)
            }
            let enElBorde = v.cuadro.joined().contains { $0 < 1e-4 || $0 > 1 - 1e-4 }
            if Set(v.ordenAsas).count != 9 || giros.contains(where: { $0 <= 0 }) { alReves += 1 }
            for asa in 0...8 {
                for (dx, dy) in [(1.0, 0.0), (-1, 0), (0, 1), (0, -1), (10, 0), (0, -10)] {
                    let de = v.lugar(asa: asa), paso = v.pasoAsa(asa, dx: dx, dy: dy)
                    let s = try d.alRecorte(de, angulo: v.angulo, ancho: 3000, alto: 2000)
                    let a = try d.alRecorte(CGPoint(x: de.x + paso.dx, y: de.y + paso.dy), angulo: v.angulo, ancho: 3000, alto: 2000)
                    let r = try d.recortando("crop.drag", "{\"handle\": \(asa), \"from\": [\(s.x), \(s.y)], \"to\": [\(a.x), \(a.y)], \"start\": \(v.rect), \"keepRatio\": false}",
                                             ancho: 3000, alto: 2000).vistaRecorte(ancho: 3000, alto: 2000)
                    if r.cuadro.joined().contains(where: { $0 < 1e-4 || $0 > 1 - 1e-4 }) { topan += 1; continue }
                    let q = r.lugar(asa: asa)
                    let mx = (q.x - de.x) * tam.width, my = (q.y - de.y) * tam.height
                    let candado = v.proporcion != nil && asa < 4, largo = hypot(mx, my), pide = 3 * abs(dx + dy)
                    probadas += 1
                    if candado { conCandado += 1 }
                    // Una centésima de píxel de holgura. Un recorte que ya tocaba el borde puede quedarse corto sin acabar en él (25-dic: 5 de
                    // 130.000): se le pide que no se pase ni vaya al revés.
                    let bien = mx * dx + my * dy > -0.01 && (enElBorde && largo < pide + 0.01 || (candado ? abs(largo - pide) < 0.01
                        : (4..<8).contains(asa) ? largo < pide + 0.01 : hypot(mx - 3 * dx, my - 3 * dy) < 0.01))
                    if !bien { mal.append("asa \(asa), flecha (\(dx), \(dy)): fue a (\(mx), \(my)); ángulo \(v.angulo), candado \(v.proporcion != nil)") }
                }
            }
        }
        exige(alReves == 0, "Tab no va en el sentido del reloj en \(alReves) de 120 recortes")
        exige(mal.isEmpty, "\(mal.count) de \(probadas) flechas no mueven el asa lo que toca: \(mal.prefix(3))")
        exige(probadas > 3000 && conCandado > 500, "sólo \(probadas) flechas sin topar, \(conCandado) con candado; topan \(topan)")
    } catch { exige(false, "T030, las asas con el teclado: \(error)") }
}

/// T030: los letreros de la herramienta de recorte y su cursor. Lo esperado, contado aquí o por el motor.
func comprobarLetrerosYCursores() {
    seccion("los letreros y el cursor de la herramienta de recorte (T030)")
    exige(GiroRecorte.texto(0) == "0,00°" && GiroRecorte.texto(-0.001) == "0,00°", "un cero, siempre igual: \(GiroRecorte.texto(-0.001))")
    exige(GiroRecorte.texto(2.5) == "+2,50°" && GiroRecorte.texto(-12.254) == "-12,25°", "\(GiroRecorte.texto(2.5)) y \(GiroRecorte.texto(-12.254))")
    var g = SystemRandomNumberGenerator()
    // Al lado del puntero, abajo a la derecha; sin sitio, al otro lado.
    let caja = CGRect(x: 100, y: 50, width: 400, height: 300), t = CGSize(width: 90, height: 22)
    exige(LetreroRecorte.sitio(CGPoint(x: 200, y: 100), tam: t, en: caja) == CGRect(x: 218, y: 114, width: 90, height: 22), "abajo a la derecha")
    exige(LetreroRecorte.sitio(CGPoint(x: 490, y: 340), tam: t, en: caja) == CGRect(x: 382, y: 304, width: 90, height: 22), "arriba a la izquierda")
    exige(LetreroRecorte.sitio(CGPoint(x: 200, y: 100), tam: t, en: caja, escala: 0.5) == CGRect(x: 209, y: 107, width: 90, height: 22),
          "la separación va en puntos de pantalla")
    var fuera = 0
    for _ in 0..<2000 {
        let c = CGRect(x: .random(in: -500...500, using: &g), y: .random(in: -500...500, using: &g),
                       width: .random(in: 60...2000, using: &g), height: .random(in: 30...2000, using: &g))
        let s = CGSize(width: .random(in: 10...60, using: &g), height: .random(in: 8...30, using: &g))
        let p = CGPoint(x: .random(in: -3000...3000, using: &g), y: .random(in: -3000...3000, using: &g))
        if !c.insetBy(dx: -1e-6, dy: -1e-6).contains(LetreroRecorte.sitio(p, tam: s, en: c)) { fuera += 1 }
    }
    exige(fuera == 0, "el letrero se sale de lo visible en \(fuera) de 2.000")
    exige(LetreroRecorte.sitio(CGPoint(x: 5, y: 5), tam: CGSize(width: 90, height: 22), en: CGRect(x: 0, y: 0, width: 40, height: 10)).origin == .zero,
          "sin sitio, desde la esquina")
    do {
        let neutro = try DocumentoRevelado.neutro()
        let tam = CGSize(width: 300, height: 200)
        var distintos = 0, probados = 0, sinGiro: [VistaRecorte] = []
        for angulo in [0, 17.5, -38] {
            for ordenes in [[], ["photo.flipHorizontal"], ["photo.rotateRight"], ["photo.flipVertical", "photo.rotateRight"]] {
                var d = try neutro.recortando("crop.set", #"{"rect": [0.3, 0.3, 0.6, 0.65]}"#, ancho: 3000, alto: 2000)
                d = try d.recortando("crop.straighten", "{\"angle\": \(angulo)}", ancho: 3000, alto: 2000)
                for o in ordenes { d = try d.recortando(o, ancho: 3000, alto: 2000) }
                let v = try d.vistaRecorte(ancho: 3000, alto: 2000)
                if angulo == 0 { sinGiro.append(v) }
                exige(v.textoTamano == "\(Int(v.recortado[0].rounded())) × \(Int(v.recortado[1].rounded())) px", "\(v.textoTamano)")
                // Lo que se ve y lo que hará el clic: el mismo reparto que `pulsacion` con el punto llevado al recorte por el motor.
                for _ in 0..<150 {
                    let p = CGPoint(x: .random(in: 0...300, using: &g), y: .random(in: 0...200, using: &g))
                    let s = try d.alRecorte(CGPoint(x: p.x / 300, y: p.y / 200), angulo: v.angulo, ancho: 3000, alto: 2000)
                    // En el filo mismo del recorte, las dos cuentas pueden redondear distinto.
                    let filo = min(abs(s.x - v.rect[0]), abs(s.x - v.rect[2]), abs(s.y - v.rect[1]), abs(s.y - v.rect[3])) < 1e-6
                    if filo { continue }
                    probados += 1
                    let clic = v.pulsacion(en: p, tam: tam, tolerancia: 12, dentro: v.contiene(s))
                    let casa = switch (clic, v.cursor(en: p, tam: tam, tolerancia: 12)) {
                    case (.asa(8), .mover), (.girar, .girar): true
                    case let (.asa(i), .estirar(e)): i < 8 && e == v.direccion(asa: i, en: tam)
                    default: false
                    }
                    if !casa { distintos += 1 }
                }
            }
        }
        exige(probados > 1500 && distintos == 0, "el cursor no dice lo que hará el clic en \(distintos) de \(probados)")
        // La dirección de cada asa, por cómo se ve: sin girar, las esquinas en diagonal y los lados rectos; un volteo cambia las
        // diagonales entre sí (el asa 0 pasa a verse arriba a la derecha).
        let derecho: [DireccionCursor] = [.noroesteSureste, .noresteSuroeste, .noroesteSureste, .noresteSuroeste, .vertical, .horizontal, .vertical, .horizontal]
        exige((0..<8).map { sinGiro[0].direccion(asa: $0, en: tam) } == derecho, "sin girar: \((0..<8).map { sinGiro[0].direccion(asa: $0, en: tam) })")
        for v in sinGiro {
            for i in 0..<8 {
                let h = v.asas(en: tam)[i], c = v.centro(en: tam)
                let dx = abs(h.x - c.x) > 1e-6, dy = abs(h.y - c.y) > 1e-6
                let vista: DireccionCursor = dx && dy ? ((h.x - c.x) * (h.y - c.y) > 0 ? .noroesteSureste : .noresteSuroeste) : (dx ? .horizontal : .vertical)
                exige(v.direccion(asa: i, en: tam) == vista, "asa \(i): \(v.direccion(asa: i, en: tam)) y se ve \(vista)")
            }
        }
        // Un recorte cuadrado en pantalla girado 45° enseña sus esquinas en vertical y en horizontal, y sus lados en diagonal.
        let cuadrado = try neutro.recortando("crop.set", #"{"rect": [0.4, 0.35, 0.6, 0.65]}"#, ancho: 3000, alto: 2000)
            .recortando("crop.straighten", #"{"angle": 45}"#, ancho: 3000, alto: 2000).vistaRecorte(ancho: 3000, alto: 2000)
        let esquinas = Set((0..<4).map { cuadrado.direccion(asa: $0, en: tam) }), lados = Set((4..<8).map { cuadrado.direccion(asa: $0, en: tam) })
        exige(esquinas == [.vertical, .horizontal] && lados == [.noroesteSureste, .noresteSuroeste], "a 45°: \(esquinas) y \(lados)")
        // 0,3 × 1.333 son 399,9 píxeles: se exportan 400.
        let quebrado = try neutro.recortando("crop.set", #"{"rect": [0.1, 0.1, 0.4, 0.6]}"#, ancho: 1333, alto: 1000).vistaRecorte(ancho: 1333, alto: 1000)
        exige(quebrado.textoTamano == "400 × 500 px", "399,9 × 500: \(quebrado.textoTamano)")
        // Una panorámica estrecha, de 240 × 20 en pantalla: sus esquinas siguen estirando en diagonal.
        let ancha = try neutro.recortando("crop.set", #"{"rect": [0.1, 0.45, 0.9, 0.55]}"#, ancho: 3000, alto: 2000).vistaRecorte(ancho: 3000, alto: 2000)
        exige((0..<8).map { ancha.direccion(asa: $0, en: tam) } == derecho, "alargado: \((0..<8).map { ancha.direccion(asa: $0, en: tam) })")
        // El cursor de girar mira hacia fuera desde el borde más cercano (los casos de Lightcraft): arriba, 0; derecha, 90°;
        // abajo, 180°; en una esquina, 45°; y dentro, arrastrando de vuelta, sigue mirando hacia fuera.
        let q = [CGPoint(x: 100, y: 100), CGPoint(x: 300, y: 100), CGPoint(x: 300, y: 300), CGPoint(x: 100, y: 300)]
        let cerca = { (a: Double, b: Double) in abs(GiroRecorte.arcoCorto(a - b)) < 1e-6 }
        for (p, dentro, r) in [((200, 60), false, 0), ((340, 200), false, 90), ((200, 340), false, 180), ((60, 200), false, -90),
                               ((340, 60), false, 45), ((200, 110), true, 0)] as [((Double, Double), Bool, Double)] {
            let a = GiroRecorte.haciaFuera(CGPoint(x: p.0, y: p.1), esquinas: q, dentro: dentro)
            exige(cerca(a, r * .pi / 180), "en \(p), \(a * 180 / .pi)° y no \(r)°")
        }
        exige(GiroRecorte.haciaFuera(CGPoint(x: 200, y: 100), esquinas: q, dentro: false) == 0, "en el mismo borde")
    } catch { exige(false, "\(error)") }
}

func comprobarVistaRecorte() {
    seccion("la vista de la herramienta de recorte por la frontera (I13.5, G3): el cuadro y el puntero van y vuelven")
    do {
        let neutro = try DocumentoRevelado.neutro()
        var d = try neutro.recortando("crop.set", #"{"rect": [0.2, 0.1, 0.7, 0.8]}"#, ancho: 3000, alto: 2000)
        d = try d.recortando("crop.straighten", #"{"angle": 6}"#, ancho: 3000, alto: 2000)
        for orden in ["", "photo.rotateRight", "photo.flipHorizontal"] {
            let doc = orden.isEmpty ? d : try d.recortando(orden, ancho: 3000, alto: 2000)
            let v = try doc.vistaRecorte(ancho: 3000, alto: 2000)
            exige(v.esquinas.count == 4, "\(orden): \(v.cuadro)")
            exige(v.tamano == (orden == "photo.rotateRight" ? [2000, 3000] : [3000, 2000]), "\(orden): tamaño \(v.tamano)")
            let geo = try JSONSerialization.jsonObject(with: Data(doc.json().utf8)) as? [String: Any]
            let crop = ((geo?["develop"] as? [String: Any])?["crop"] as? [String: Any])?["geometry"] as? [String: Any]
            let rr = crop?["rect"] as? [String: Double] ?? [:]
            let esperadas = [CGPoint(x: rr["x0"] ?? .nan, y: rr["y0"] ?? .nan), CGPoint(x: rr["x1"] ?? .nan, y: rr["y0"] ?? .nan),
                             CGPoint(x: rr["x1"] ?? .nan, y: rr["y1"] ?? .nan), CGPoint(x: rr["x0"] ?? .nan, y: rr["y1"] ?? .nan)]
            for (i, q) in v.esquinas.enumerated() {
                let p = try doc.alRecorte(q, angulo: v.angulo, ancho: 3000, alto: 2000)
                exige(abs(p.x - esperadas[i].x) < 1e-9 && abs(p.y - esperadas[i].y) < 1e-9, "\(orden) asa \(i): \(p) frente a \(esperadas[i])")
            }
        }
        // Qué hace una pulsación (el `begin` de Lightcraft): la primera asa a menos de 12, en su orden; dentro, mover; fuera,
        // girar. El recorte [0,2–0,7] × [0,1–0,8] sin ángulo en un lienzo de 300 × 200.
        let v = try neutro.recortando("crop.set", #"{"rect": [0.2, 0.1, 0.7, 0.8]}"#, ancho: 3000, alto: 2000)
            .vistaRecorte(ancho: 3000, alto: 2000)
        let tam = CGSize(width: 300, height: 200)
        let asas = v.asas(en: tam)
        let esperadas: [(Double, Double)] = [(60, 20), (210, 20), (210, 160), (60, 160), (135, 20), (210, 90), (135, 160), (60, 90)]
        exige(asas.count == 8 && zip(asas, esperadas).allSatisfy { abs($0.x - $1.0) < 1e-9 && abs($0.y - $1.1) < 1e-9 }, "asas \(asas)")
        for (i, h) in asas.enumerated() {
            exige(v.pulsacion(en: CGPoint(x: h.x + 11.9, y: h.y), tam: tam, tolerancia: 12, dentro: false) == .asa(i), "asa \(i) a 11,9")
            exige(v.pulsacion(en: CGPoint(x: h.x + 12, y: h.y), tam: tam, tolerancia: 12, dentro: false) != .asa(i), "asa \(i) a 12")
        }
        // Dos asas a menos de 12 (un recorte diminuto): gana la primera, no la más cercana.
        // (120, 20) está a 60 del asa 0 y a 15 del asa 4: con tolerancia 100, la 0.
        exige(v.pulsacion(en: CGPoint(x: 120, y: 20), tam: tam, tolerancia: 100, dentro: true) == .asa(0), "gana la primera asa")
        exige(v.pulsacion(en: CGPoint(x: 135, y: 90), tam: tam, tolerancia: 12, dentro: true) == .asa(8), "dentro, mover")
        exige(v.pulsacion(en: CGPoint(x: 280, y: 190), tam: tam, tolerancia: 12, dentro: false) == .girar, "fuera, girar")
        exige(v.contiene(CGPoint(x: 0.2, y: 0.1)) && !v.contiene(CGPoint(x: 0.7, y: 0.5)) && !v.contiene(CGPoint(x: 0.5, y: 0.8)),
              "el rect es semiabierto, como el de Lightcraft")
        exige(abs(v.centro(en: tam).x - 135) < 1e-9 && abs(v.centro(en: tam).y - 90) < 1e-9, "centro \(v.centro(en: tam))")
        // El giro: el paso más corto cruza ±π sin saltar una vuelta; el ángulo va contra el puntero, un volteo lo refleja,
        // dos no, se acota a ±45° y se redondea a la centésima.
        exige(abs(GiroRecorte.arcoCorto(3.1 - (-3.1)) - (6.2 - 2 * .pi)) < 1e-12, "arco corto cruzando π")
        exige(abs(GiroRecorte.arcoCorto(-0.5) + 0.5) < 1e-12 && abs(GiroRecorte.arcoCorto(7) - (7 - 2 * .pi)) < 1e-12, "arco corto")
        let r10 = 10 * Double.pi / 180
        exige(GiroRecorte.angulo(desde: 2, giro: r10, volteo: [false, false]) == -8, "contra el puntero")
        exige(GiroRecorte.angulo(desde: 2, giro: r10, volteo: [true, false]) == 12, "un volteo lo refleja")
        exige(GiroRecorte.angulo(desde: 2, giro: r10, volteo: [true, true]) == -8, "dos volteos, no")
        exige(GiroRecorte.angulo(desde: 0, giro: -1, volteo: [false, false]) == 45, "acotado a 45")
        exige(GiroRecorte.angulo(desde: 0.004, giro: 0, volteo: [false, false]) == 0, "a la centésima")
        // El nombre de la proporción (`aspect_label`): libre, la de la foto, la de la lista en cualquier orientación, o la cuenta.
        let lista = try ProporcionRecorte.lista()
        exige(v.nombreProporcion(lista) == "Libre", "sin bloquear: \(v.nombreProporcion(lista))")
        for (id, nombre) in [("original", "Original"), ("4x5", "4 × 5 / 8 × 10"), ("16x9", "16 × 9"), ("5x7", "5 × 7"), ("13x18", "13 × 18"), ("210x297", "A4"),
                             ("1.19x1", "1,19 : 1 (El faro)"), ("11x8", "1,375 : 1 (Academia)"), ("65x24", "65 × 24 (XPan)")] {
            let b = try neutro.recortando("crop.aspect", #"{"aspect": "\#(id)"}"#, ancho: 3000, alto: 2000).vistaRecorte(ancho: 3000, alto: 2000)
            exige(b.nombreProporcion(lista) == nombre, "\(id): \(b.nombreProporcion(lista))")
        }
        // 1,37 ya tiene nombre desde T049 (es como se escribe a menudo la de la Academia, 1,375); 1,45, no.
        for (n, nombre) in [(137, "1,375 : 1 (Academia)"), (145, "1,45 : 1")] {
            let c = try neutro.recortando("crop.aspect", "{\"aspect\": [\(n), 100]}", ancho: 3000, alto: 2000).vistaRecorte(ancho: 3000, alto: 2000)
            exige(c.nombreProporcion(lista) == nombre, "a medida, \(n): \(c.nombreProporcion(lista))")
        }
    } catch { exige(false, "la vista del recorte: \(error)") }
}

func comprobarGeometria() {
    seccion("la geometría por la frontera (I13.5, G4): el «Auto», la línea de enderezar, la perspectiva y «Restringir»")
    do {
        let neutro = try DocumentoRevelado.neutro()
        let geo = fixtures.appendingPathComponent("geometria")
        // El «Auto»: el horizonte a −4,5° del fixture se halla; uno a −6°, más allá del tope de 5° de Lightcraft, no cambia nada
        // (en las «manchas», Lightcraft sí halla 4,17° en sus bordes: el oráculo de G4).
        let s = try SesionMotor(ruta: geo.appendingPathComponent("horizonte_m45.png").path)
        let (d, a) = try s.autoEnderezar(neutro)
        exige(a.map { abs($0 + 4.5) < 0.1 } == true, "el «Auto» del horizonte a −4,5°: \(a.map { "\($0)" } ?? "nada")")
        let v = try d.vistaRecorte(ancho: 1800, alto: 1200)
        exige(a.map { v.angulo == ($0 * 100).rounded() / 100 } == true, "el recorte no quedó en el ángulo hallado: \(v.angulo)")
        let m6 = try SesionMotor(ruta: geo.appendingPathComponent("horizonte_m6.png").path)
        let (igual, nada) = try m6.autoEnderezar(neutro)
        exige(nada == nil && igual == neutro, "más allá de 5°, el «Auto» no debe hallar nada ni cambiar el documento")
        // La perspectiva: en vertical no hay verticales, así que nivela y lo dice en español; «Sin corrección», sin nota.
        let (pv, nota) = try s.perspectiva(neutro, modo: "vertical")
        exige(nota == "Sin corrección vertical: hay pocas líneas rectas. En su lugar, se niveló la foto. Prueba con «Guiada»: dibuja dos líneas sobre lo que debería ser vertical.", "nota: \(nota ?? "ninguna")")
        exige(try pv.vistaRecorte(ancho: 1800, alto: 1200).perspectiva == "vertical", "el modo no quedó en el documento")
        let (po, sinNota) = try s.perspectiva(pv, modo: "off")
        let modoOff = try po.vistaRecorte(ancho: 1800, alto: 1200).perspectiva
        exige(sinNota == nil && modoOff == "off", "«Sin corrección»: \(sinNota ?? "") \(modoOff)")
        do {
            _ = try s.perspectiva(neutro, modo: "torcida")
            exige(false, "se aceptó un modo desconocido")
        } catch let e as CedarError { exige(e.mensaje.contains("geometry.upright"), "«\(e.mensaje)»") }
        // La guiada (T034): dos líneas torcidas quedan derechas; un clic coge el extremo o la línea, y mover y quitar dejan las demás.
        let (an, al) = (1800, 1200), lienzo = CGSize(width: 900, height: 600)
        let punto = { (x: Double, y: Double) in CGPoint(x: x, y: y) }
        exige(try neutro.vistaLineas(ancho: an, alto: al).isEmpty, "sin perspectiva guiada hay líneas")
        let una = try neutro.conLinea(.dibujar(punto(0.25, 0.1), punto(0.3, 0.9)), ancho: an, alto: al)
        let dos = try una.conLinea(.dibujar(punto(0.75, 0.1), punto(0.7, 0.9)), ancho: an, alto: al)
        let l = try dos.vistaLineas(ancho: an, alto: al)
        exige(try dos.vistaRecorte(ancho: an, alto: al).perspectiva == "guided", "dibujar no deja la perspectiva en guiada")
        exige(l.count == 2 && l.allSatisfy { x in x.a.flatMap { a in x.b.map { abs(a.x - $0.x) < 1e-9 && abs(a.y - $0.y) > 0.5 } } == true }, "las líneas no quedan derechas: \(l)")
        if l.count == 2, let a = l[1].a, let b = l[1].b {
            let toca = { (p: CGPoint) in try dos.agarreLinea(en: p, lienzo: lienzo, tolerancia: 8, ancho: an, alto: al) }
            exige(try toca(b) == AgarreLinea(linea: 1, extremo: 1), "el extremo no se coge")
            exige(try toca(punto(a.x, (a.y + b.y) / 2)) == AgarreLinea(linea: 1, extremo: nil), "la línea no se coge por el medio")
            exige(try toca(punto(0.5, 0.5)) == nil, "se coge una línea donde no la hay")
            let movida = try dos.conLinea(.mover(AgarreLinea(linea: 1, extremo: 1), a: punto(b.x + 0.02, b.y)), ancho: an, alto: al)
            let lm = try movida.vistaLineas(ancho: an, alto: al)
            exige(movida != dos && lm.count == 2, "mover un extremo no cambia nada, o pierde líneas: \(lm)")
        }
        exige(try dos.conLinea(.quitar(0), ancho: an, alto: al).vistaLineas(ancho: an, alto: al).count == 1, "quitar una no deja la otra")
        exige(try una.conLinea(.dibujar(punto(0.5, 0.5), punto(0.505, 0.505)), ancho: an, alto: al) == una, "una línea de medio punto se guarda")
        // Tab recorre los extremos y da la vuelta; ⇧Tab, al revés.
        var g = AgarreLinea(linea: 0, extremo: -1), vuelta: [[Int]] = []
        for atras in [false, false, false, false, false, true, true] {
            g = g.siguiente(entre: 2, atras: atras)
            vuelta.append([g.linea, g.extremo ?? -1])
        }
        exige(vuelta == [[0, 0], [0, 1], [1, 0], [1, 1], [0, 0], [1, 1], [1, 0]], "Tab entre los extremos: \(vuelta)")
        // «Restringir al recorte» y un deslizador de geometría, por la frontera del recorte: girar la foto encoge el recorte.
        var r = try neutro.recortando("develop.merge", #"{"settings": {"geometry": {"constrain_crop": true}}}"#, ancho: 3000, alto: 2000)
        r = try r.recortando("develop.set", #"{"control": "geometry.rotate", "value": 6.5}"#, ancho: 3000, alto: 2000)
        let vr = try r.vistaRecorte(ancho: 3000, alto: 2000)
        exige(vr.restringir && vr.rect[0] > 0.01 && vr.rect[3] < 0.99, "con «Restringir», el recorte entero no se encogió: \(vr.rect)")
        exige(try r.valor("geometry.rotate") == 6.5, "el deslizador no quedó en el documento")
        // La línea de enderezar (`straighten_angle` con la foto derecha): contra la línea, doblada al eje más cercano, un
        // volteo la refleja y dos no.
        for (g, vol, esperado) in [(10.0, [false, false], -10.0), (-80, [false, false], -10), (100, [false, false], -10),
                                   (10, [true, false], 10), (10, [true, true], -10), (46, [false, false], 44),
                                   (-3.456, [false, false], 3.46), (.nan, [false, false], 0)] {
            exige(GiroRecorte.conLinea(grados: g, volteo: vol) == esperado, "línea a \(g)° \(vol): \(GiroRecorte.conLinea(grados: g, volteo: vol))")
        }
        // El inspector enseña «Geometría» con sus siete deslizadores, por el recorte, y los seis modos de la perspectiva.
        let sec = try SeccionInspector.de(material: "digital").first { $0.id == "geometria" }
        exige(sec?.porElRecorte == true && sec?.controles.count == 7, "«Geometría»: \(sec?.controles.map(\.id) ?? [])")
        exige(sec?.perspectiva?.map(\.id) == ["off", "auto", "level", "vertical", "full", "guided"], "modos: \(sec?.perspectiva?.map(\.id) ?? [])")
        // T034: «Óptica» también va por el recorte (deforma la foto); las demás secciones, no.
        let porElRecorte = try SeccionInspector.de(material: "digital").filter { $0.porElRecorte == true }.map(\.id)
        exige(porElRecorte == ["optica", "geometria"], "por el recorte: \(porElRecorte)")
    } catch { exige(false, "la geometría: \(error)") }
}

func comprobarGuias() {
    seccion("las guías del recorte por la frontera (I13.5, G2): las siete de Lightcraft, dentro del recorte")
    do {
        let g = try GuiaRecorte.lista()
        exige(g.map(\.id) == ["thirds", "grid", "golden", "diagonal", "triangle", "spiral", "none"], "guías: \(g.map(\.id))")
        for guia in g {
            for o in 0..<4 {
                let t = try guia.trazos(orientacion: o, ancho: 3000, alto: 2000)
                exige(t.isEmpty == (guia.id == "none"), "\(guia.id): \(t.count) trazos")
                exige(t.joined().allSatisfy { (-1e-4...1.0001).contains($0.x) && (-1e-4...1.0001).contains($0.y) }, "\(guia.id) \(o) se sale")
            }
        }
        let tercios = try g[0].trazos(orientacion: 0, ancho: 3, alto: 2)
        exige(tercios.count == 4 && abs(tercios[0][0].x - 1.0 / 3.0) < 1e-6, "tercios: \(tercios)")
        let triangulo = try g[4].trazos(orientacion: 1, ancho: 3, alto: 2)
        exige(triangulo.first == [CGPoint(x: 1, y: 0), CGPoint(x: 0, y: 1)], "el triángulo reflejado: \(triangulo.first ?? [])")
        do {
            _ = try GuiaRecorte(id: "rejilla", nombre: "").trazos(orientacion: 0, ancho: 3, alto: 2)
            exige(false, "se aceptó una guía desconocida")
        } catch let e as CedarError { exige(e.mensaje.contains("rejilla"), "«\(e.mensaje)»") }
    } catch { exige(false, "las guías: \(error)") }
}

func comprobarRepartoDeContactos() {
    seccion("el reparto de la hoja de contactos (T077, H2 y H3): de 1 a 200 fotos de cualquier forma, dentro, sin pisarse ni deformarse")
    var azar: UInt64 = 77
    func medida() -> Double { azar = azar &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407; return Double(40 + Int(azar >> 33) % 3000) }
    let apaisada = CGSize(width: 3000, height: 2000), vertical = CGSize(width: 2000, height: 3000)
    let carretes: [(String, [CGSize?])] = [
        ("apaisadas", (0..<200).map { _ in apaisada }), ("verticales", (0..<200).map { _ in vertical }),
        ("una vertical de cada siete", (0..<200).map { $0 % 7 == 3 ? vertical : apaisada }),
        ("de cualquier forma, y huecos", (0..<200).map { $0 % 11 == 5 ? nil : CGSize(width: medida(), height: medida()) }),
    ]
    for (nombre, papel) in [("A4", CGSize(width: 595.28, height: 841.89)), ("Carta", CGSize(width: 612, height: 792))] {
        // Los márgenes, los 44 puntos de la cabecera y los 14 del número de página, escritos aquí: si cambian, que se note.
        let libre = CGRect(x: 28, y: 28 + 14, width: papel.width - 56, height: papel.height - 56 - 44 - 14).insetBy(dx: -0.01, dy: -0.01)
        for (cuales, todas) in carretes {
            var malas: [String] = [], anterior = Double.infinity
            for n in 1...200 {
                let formas = Array(todas.prefix(n)), c = HojaContactos.casillas(formas, papel: papel)
                guard c.count == n else { malas.append("\(n): \(c.count) casillas"); continue }
                let lado = c[0].pie.width
                if lado > anterior + 1e-9 { malas.append("\(n): crecen (\(anterior) → \(lado))") }
                anterior = lado
                // Las páginas, seguidas desde la primera y sin ninguna vacía.
                let paginas = c.map(\.pagina)
                if paginas != paginas.sorted() || Set(paginas).count != paginas[n - 1] + 1 || paginas[0] != 0 { malas.append("\(n): páginas \(Set(paginas).sorted())") }
                for (i, a) in c.enumerated() {
                    let f = formas[i] ?? apaisada
                    // Sin deformarse, todas con el mismo lado mayor, centradas en su columna y apoyadas en su número.
                    if abs(a.marco.width * f.height - a.marco.height * f.width) > 1e-6 * f.width * f.height || abs(max(a.marco.width, a.marco.height) - lado) > 1e-6
                        || abs(a.marco.midX - a.pie.midX) > 1e-6 || abs(a.marco.minY - a.pie.maxY) > 1e-6 { malas.append("\(n), \(i): \(f) en \(a)") }
                    if !libre.contains(a.marco.union(a.pie)) { malas.append("\(n), \(i): se sale") }
                    for b in c[(i + 1)...] where b.pagina == a.pagina && a.marco.union(a.pie).insetBy(dx: 1e-6, dy: 1e-6).intersects(b.marco.union(b.pie)) {
                        malas.append("\(n): la \(i) pisa otra")
                    }
                    guard i > 0 else { continue }
                    // En orden de lectura: a la derecha en la misma fila, o en una de más abajo, o en otra página porque ya no cabía.
                    let z = c[i - 1]
                    let mismaFila = z.pagina == a.pagina && a.pie.minX > z.pie.maxX && a.pie.minY == z.pie.minY
                    let filaSiguiente = z.pagina == a.pagina && a.pie.minX == 28 && a.marco.maxY < z.pie.minY
                    let otraPagina = z.pagina + 1 == a.pagina && a.pie.minX == 28
                    if !(mismaFila || filaSiguiente || otraPagina) { malas.append("\(n), \(i): fuera de orden") }
                    if otraPagina {
                        let fila = c[i...].prefix { $0.pie.minY == a.pie.minY && $0.pagina == a.pagina }.map(\.marco.height).max() ?? 0
                        if z.pie.minY - 6 - fila - 13 > libre.minY + 0.02 { malas.append("\(n), \(i): otra página y aún cabía") }
                    }
                }
            }
            exige(malas.isEmpty, "\(nombre), \(cuales): \(malas.count) fallos: \(malas.prefix(4))")
            func lado(_ n: Int) -> Double { HojaContactos.casillas(Array(todas.prefix(n)), papel: papel)[0].pie.width }
            for n in [24, 36, 37, 40] {
                exige(HojaContactos.casillas(Array(todas.prefix(n)), papel: papel).last?.pagina == 0, "\(nombre), \(cuales): \(n) no caben en una página")
            }
            // 25 mm: por debajo ya no se juzga una foto.
            exige(lado(12) > lado(36) * 1.2 && lado(40) > 25 / 25.4 * 72, "\(nombre), \(cuales): con 12, \(lado(12)) puntos; con 36, \(lado(36)); con 40, \(lado(40))")
        }
    }
    let a4 = CGSize(width: 595.28, height: 841.89)
    exige(HojaContactos.casillas([], papel: a4).isEmpty, "ninguna foto, ninguna casilla")
    // Un carrete normal, de 36 apaisadas, a cinco columnas: 36 mm de ancho, el tamaño del negativo.
    let normal = HojaContactos.casillas(Array(repeating: apaisada, count: 36), papel: a4)[0].marco.width * 25.4 / 72
    exige(abs(normal - 36.4) < 0.1, "un carrete de 36 apaisadas sale a \(normal) mm")
}

/// Los JPEG que lleva una página de un PDF, tal cual, por orden de su nombre en ella.
func jpegsDePagina(_ p: CGPDFPage) -> [Data] {
    guard let d = p.dictionary else { return [] }
    var recursos: CGPDFDictionaryRef?, objetos: CGPDFDictionaryRef?
    guard CGPDFDictionaryGetDictionary(d, "Resources", &recursos), let recursos, CGPDFDictionaryGetDictionary(recursos, "XObject", &objetos),
          let objetos else { return [] }
    var out: [(String, Data)] = []
    CGPDFDictionaryApplyBlock(objetos, { clave, objeto, _ in
        var s: CGPDFStreamRef?, f = CGPDFDataFormat.raw
        if CGPDFObjectGetValue(objeto, .stream, &s), let s, let datos = CGPDFStreamCopyData(s, &f), f == .jpegEncoded {
            out.append((String(cString: clave), datos as Data))
        }
        return true
    }, nil)
    return out.sorted { $0.0.localizedStandardCompare($1.0) == .orderedAscending }.map(\.1)
}

func comprobarHojaDeContactos() {
    seccion("la hoja de contactos en PDF (T077): lo exportado de cada foto, en su sitio y con su número; huecos, y sin perder la que había")
    do {
        let fm = FileManager.default
        let dir = tmp.appendingPathComponent("t077"), reveladas = dir.appendingPathComponent("reveladas"), destino = dir.appendingPathComponent("hoja.pdf")
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        // Cuatro fotos distintas, una de ellas con otro revelado y otra girada (sale en vertical).
        let neutro = try DocumentoRevelado.neutro()
        let sCamara = try SesionMotor(ruta: fixtures.appendingPathComponent("meta_camara.jpg").path)
        let girada = try neutro.recortando("photo.rotateRight", "{}", ancho: Int(sCamara.info.width), alto: Int(sCamara.info.height))
        let nombres: [(String, any DocumentoMotor)] = [("srgb_q90.jpg", neutro), ("meta_camara.jpg", girada), ("p3_16.tif", neutro),
                                                       ("srgb_q90.jpg", try neutro.conPreset("lc.vivid-pop", cantidad: 100))]
        let inf = try exportarLote(nombres.map { (fixtures.appendingPathComponent($0.0).path, $0.1) }, a: reveladas.path, receta: try HojaContactos.receta())
        let salidas = inf.entradas.compactMap { e -> InformeExportacion? in if case let .exportada(r) = e.resultado { r } else { nil } }
        exige(salidas.count == 4, "no se revelaron las cuatro: \(inf.entradas.map(\.resultado))")
        exige(salidas.allSatisfy { max($0.width, $0.height) <= 800 && $0.profile?.contains("sRGB") == true && ($0.metadata ?? []).allSatisfy { $0 == "resolution" } },
              "tamaño, perfil o metadatos: \(salidas.map { "\($0.width)×\($0.height) \($0.profile ?? "") \($0.metadata ?? [])" })")
        // Una foto grande sale a 800 de lado mayor; las de arriba, que son más pequeñas, no se amplían.
        let grande = dir.appendingPathComponent("grande.tif")
        var rampa = [UInt16](repeating: 30000, count: 1800 * 1200 * 4)
        for i in 0..<(1800 * 1200) { rampa[i * 4] = UInt16(i % 1800 * 36); rampa[i * 4 + 1] = UInt16(i / 1800 * 54) }
        try escribirTiff16(rampa, 1800, 1200, en: grande)
        let reducida = try exportarLote([(grande.path, neutro)], a: dir.appendingPathComponent("grande").path, receta: try HojaContactos.receta())
        if case let .exportada(r) = reducida.entradas[0].resultado { exige(r.width == 800 && r.height == 533, "la grande, a \(r.width)×\(r.height)") } else {
            exige(false, "la grande: \(reducida.entradas[0].resultado)")
        }
        exige(salidas[0].width == 240, "una pequeña se amplió a \(salidas[0].width)")
        var fotos = zip(salidas, ["1", "2", "2A", "12"]).map { HojaContactos.Foto(imagen: URL(fileURLWithPath: $0.path), pie: $1) }
        fotos.append(HojaContactos.Foto(imagen: nil, pie: "13"))
        let a4 = CGSize(width: 595.28, height: 841.89)
        try HojaContactos.escribir(titulo: "Carrete de prueba", datos: "Kodak Tri-X 400 · expuesta a 800", fotos: fotos, papel: a4, en: destino)
        guard let doc = PDFDocument(url: destino), let hoja = doc.page(at: 0), let cg = hoja.pageRef else { exige(false, "no es un PDF"); return }
        exige(doc.pageCount == 1 && cg.getBoxRect(.mediaBox).size == a4, "\(doc.pageCount) páginas de \(cg.getBoxRect(.mediaBox).size)")
        let todo = doc.string ?? ""
        exige(todo.contains("Carrete de prueba") && todo.contains("Kodak Tri-X 400 · expuesta a 800"), "la cabecera no se puede buscar: «\(todo)»")
        exige(!todo.contains("1 de 1"), "una sola página, numerada")

        // H1: los mismos JPEG, sin comprimirlos otra vez, y dibujados cada uno en su casilla.
        let exportados = try salidas.map { try Data(contentsOf: URL(fileURLWithPath: $0.path)) }
        exige(Set(jpegsDePagina(cg)) == Set(exportados), "el PDF no lleva los JPEG exportados: \(jpegsDePagina(cg).map(\.count)) y \(exportados.map(\.count))")
        let formas = salidas.map { Optional(CGSize(width: $0.width, height: $0.height)) }
        let sitio = HojaContactos.casillas(formas + [nil], papel: a4), k = 3.0
        func lienzo(_ w: Int, _ h: Int) -> CGContext {
            let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                              bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            c.interpolationQuality = .high
            c.setFillColor(CGColor(gray: 1, alpha: 1))
            c.fill(CGRect(x: 0, y: 0, width: w, height: h))
            return c
        }
        func muestras(_ i: CGImage) -> [UInt8] {
            let c = lienzo(i.width, i.height)
            c.draw(i, in: CGRect(x: 0, y: 0, width: i.width, height: i.height))
            return Array(UnsafeRawBufferPointer(start: c.data!, count: i.width * i.height * 4))
        }
        let dibujada = lienzo(Int(a4.width * k), Int(a4.height * k))
        dibujada.scaleBy(x: k, y: k)
        dibujada.drawPDFPage(cg)
        let pagina = dibujada.makeImage()!
        func diferencia(_ foto: Int, en casilla: Int) -> Double {
            let img = CGImageSourceCreateImageAtIndex(CGImageSourceCreateWithURL(fotos[foto].imagen! as CFURL, nil)!, 0, nil)!
            let r = sitio[casilla].marco
            // Dos píxeles hacia dentro: en el borde se mezcla con el papel.
            let px = CGRect(x: r.minX * k, y: Double(pagina.height) - r.maxY * k, width: r.width * k, height: r.height * k).integral.insetBy(dx: 2, dy: 2)
            let sola = lienzo(pagina.width, pagina.height)
            sola.scaleBy(x: k, y: k)
            sola.draw(img, in: r)
            let a = muestras(pagina.cropping(to: px)!), b = muestras(sola.makeImage()!.cropping(to: px)!)
            return zip(a, b).reduce(0.0) { $0 + abs(Double($1.0) - Double($1.1)) } / Double(a.count) * 4 / 3
        }
        for i in 0..<4 {
            exige(diferencia(i, en: i) <= 3, "la foto \(i) no es la exportada: a \(diferencia(i, en: i)) niveles")
            exige(hoja.selection(for: sitio[i].pie)?.string?.trimmingCharacters(in: .whitespacesAndNewlines) == fotos[i].pie,
                  "el pie de la \(i): «\(hoja.selection(for: sitio[i].pie)?.string ?? "")»")
        }
        // Control de la medida: otra foto en esa casilla se nota.
        exige(diferencia(2, en: 0) > 10, "la medida no distingue una foto de otra: \(diferencia(2, en: 0))")
        exige(salidas[1].height > salidas[1].width, "la girada no sale en vertical: \(salidas[1].width)×\(salidas[1].height)")

        // H4: la que falta deja su hueco, con su número.
        exige(hoja.selection(for: sitio[4].marco)?.string?.contains("No se pudo revelar") == true, "el hueco no lo dice: «\(hoja.selection(for: sitio[4].marco)?.string ?? "")»")
        exige(hoja.selection(for: sitio[4].pie)?.string?.contains("13") == true, "el hueco, sin número")

        // Si algo falla, la hoja que había sigue ahí y no queda nada a medias.
        let buena = try Data(contentsOf: destino)
        let rota = dir.appendingPathComponent("rota.jpg")
        try Data("no es una foto".utf8).write(to: rota)
        do {
            try HojaContactos.escribir(titulo: "Otra", datos: "", fotos: fotos + [.init(imagen: rota, pie: "14")], papel: a4, en: destino)
            exige(false, "se aceptó una foto que no se puede leer")
        } catch let e as CedarError { exige(e.mensaje.contains("rota.jpg"), "«\(e.mensaje)»") }
        let sigue = try Data(contentsOf: destino)
        exige(sigue == buena, "se perdió la hoja que había")
        let quedan = try fm.contentsOfDirectory(atPath: dir.path).sorted()
        exige(quedan == ["grande", "grande.tif", "hoja.pdf", "reveladas", "rota.jpg"], "quedan restos: \(quedan)")
        // Tampoco si lo que falla es el último paso: la hoja que había, bloqueada en el Finder.
        try fm.setAttributes([.immutable: true], ofItemAtPath: destino.path)
        defer { try? fm.setAttributes([.immutable: false], ofItemAtPath: destino.path) }
        do {
            try HojaContactos.escribir(titulo: "Otra", datos: "", fotos: fotos, papel: a4, en: destino)
            exige(false, "se sustituyó una hoja bloqueada")
        } catch {}
        let bloqueada = try Data(contentsOf: destino)
        exige(bloqueada == buena, "se perdió la hoja bloqueada")
        let trasBloqueo = try fm.contentsOfDirectory(atPath: dir.path).sorted()
        exige(trasBloqueo == quedan, "el fallo del final deja restos: \(trasBloqueo)")
        try fm.setAttributes([.immutable: false], ofItemAtPath: destino.path)
        // Y si sale bien, la sustituye.
        try HojaContactos.escribir(titulo: "Otra", datos: "", fotos: (1...90).map { .init(imagen: fotos[$0 % 4].imagen, pie: "\($0)") }, papel: a4, en: destino)
        let nueva = PDFDocument(url: destino)
        exige(nueva?.pageCount == 2 && nueva?.string?.contains("Otra") == true && nueva?.string?.contains("2 de 2") == true, "la de 90: \(nueva?.pageCount ?? 0) páginas")
        for vacia in [[HojaContactos.Foto]()] {
            do { try HojaContactos.escribir(titulo: "Nada", datos: "", fotos: vacia, papel: a4, en: dir.appendingPathComponent("nada.pdf")); exige(false, "una hoja sin fotos") } catch {}
            exige(!fm.fileExists(atPath: dir.appendingPathComponent("nada.pdf").path), "dejó un PDF vacío")
        }
        // Un revelado de 0.1 sólo se exporta entero y en su espacio: su foto sale igual que se ve en la app, a 800 y sin engordar el PDF.
        var v1 = DocumentoEdicion.neutro
        v1.exposicion = 0.7
        let viejos = [grande.path, fixtures.appendingPathComponent("p3_16.tif").path, fixtures.appendingPathComponent("meta_camara.jpg").path]
        let conLaNueva = try exportarLote(viejos.map { ($0, v1) }, a: dir.appendingPathComponent("v1_no").path, receta: try HojaContactos.receta())
        exige(conLaNueva.entradas.allSatisfy { if case .fallida = $0.resultado { true } else { false } }, "0.1 ya se exporta a otro tamaño: sobra su receta")
        let enteras = try exportarLote(viejos.map { ($0, v1) }, a: dir.appendingPathComponent("v1").path, receta: try HojaContactos.recetaAntigua())
            .entradas.compactMap { e -> InformeExportacion? in if case let .exportada(r) = e.resultado { r } else { nil } }
        exige(enteras.prefix(2).map(\.width) == [1800, 240] && enteras.count == 3 && enteras.allSatisfy { ($0.metadata ?? []).allSatisfy { $0 == "resolution" } }, "las de 0.1: \(enteras.map { "\($0.width) \($0.metadata ?? [])" })")
        try HojaContactos.escribir(titulo: "0.1", datos: "", fotos: enteras.map { .init(imagen: URL(fileURLWithPath: $0.path), pie: "1") }, papel: a4, en: destino)
        if let p = PDFDocument(url: destino)?.page(at: 0)?.pageRef {
            let dentro = jpegsDePagina(p).compactMap { d in CGImageSourceCreateWithData(d as CFData, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) } }
            exige(dentro.prefix(2).map(\.width) == [800, 240], "en el PDF miden \(dentro.map(\.width))")
            exige(dentro.first?.colorSpace?.name == CGColorSpace.sRGB, "la reducida va en \(String(describing: dentro.first?.colorSpace?.name))")
            for (ruta, d) in zip(viejos, dentro) {
                // Lo que se ve entero, dibujado al tamaño de la hoja.
                let vista = try SesionMotor(ruta: ruta).revelar(v1, ladoMayor: 0), l = lienzo(d.width, d.height)
                l.draw(vista, in: CGRect(x: 0, y: 0, width: d.width, height: d.height))
                let (a, b) = (muestras(d), muestras(l.makeImage()!))
                var suma = 0
                for i in a.indices { suma += abs(Int(a[i]) - Int(b[i])) }
                let media = Double(suma) / Double(a.count)
                exige(media <= 3, "\((ruta as NSString).lastPathComponent), de 0.1: a \(media) niveles de lo que se ve")
            }
        } else { exige(false, "la hoja de las de 0.1 no es un PDF") }
        // Un nombre larguísimo se corta por el medio y no pisa al de al lado: entre dos pies no hay más que papel.
        let largo = String(repeating: "vacaciones", count: 9) + "0042.tif"
        try HojaContactos.escribir(titulo: "Largos", datos: "", fotos: (0..<3).map { _ in .init(imagen: fotos[0].imagen, pie: largo) }, papel: a4, en: destino)
        guard let p = PDFDocument(url: destino)?.page(at: 0), let pcg = p.pageRef else { exige(false, "la de nombres largos no es un PDF"); return }
        let l = lienzo(Int(a4.width * k), Int(a4.height * k))
        l.scaleBy(x: k, y: k)
        l.drawPDFPage(pcg)
        let sitios = HojaContactos.casillas([formas[0], formas[0], formas[0]], papel: a4), dibujo = l.makeImage()!
        for (i, c) in sitios.enumerated() {
            let s = p.selection(for: c.pie)?.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            exige(s.hasPrefix("vacaciones") && s.hasSuffix("0042.tif") && s.count < largo.count, "el nombre largo: «\(s)»")
            guard i > 0 else { continue }
            let entre = CGRect(x: sitios[i - 1].pie.maxX * k + 2, y: Double(dibujo.height) - c.pie.maxY * k, width: 6 * k - 4, height: 13 * k).integral
            exige(muestras(dibujo.cropping(to: entre)!).allSatisfy { $0 >= 250 }, "un nombre se sale de su casilla (\(i))")
        }
    } catch { exige(false, "la hoja de contactos: \(error)") }
}
