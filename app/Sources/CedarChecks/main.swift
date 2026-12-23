// Comprobaciones de la capa Swift (DT001: sin XCTest con las Command Line Tools). Sale 1 si alguna falla y dice cuál.
// Uso: swift run CedarChecks   (desde app/, con el motor compilado: scripts/compilar_motor.sh)
import CedarKit
import CoreGraphics
import CryptoKit
import Foundation
import ImageIO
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
        // El recorte del revelado: aparece al subir y se va al volver.
        let subido = try s.mapaCaptura(try medido.fijando("light.exposure", 3), ladoMayor: 0)
        let neutroMapa = try s.mapaCaptura(medido, ladoMayor: 0)
        print("    diapositiva: recortado por el revelado con +3 EV \(subido.cuenta(.reveladoAlto)), en neutro \(neutroMapa.cuenta(.reveladoAlto))")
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
            do { try f(); return "pasó" } catch let e as CedarError { return e.mensaje } catch { return "\(error)" }
        }
        let repetido = error { try lib.renombrarVersion(prueba.id, nombre: principal.name) }
        exige(repetido.contains("ya tiene una versión «\(principal.name)»"), "renombrar con un nombre repetido: \(repetido)")
        let vacio = error { try lib.renombrarVersion(prueba.id, nombre: "   ") }
        exige(vacio.contains("necesita un nombre"), "renombrar sin nombre: \(vacio)")
        let creadaRepetida = error { _ = try lib.crearVersion(foto: f.id, nombre: "Prueba 2", d0) }
        exige(creadaRepetida.contains("ya tiene una versión «Prueba 2»"), "crear con un nombre repetido: \(creadaRepetida)")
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
    comprobarRecetasDeExportacion()
    comprobarLotes()
    comprobarCamposDeExportacion()
    comprobarNombresYDestino()
    comprobarRecetasDeRevelado()
    comprobarCantidadYFavoritas()
    comprobarRecorte()
    comprobarGuias()
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        await comprobarSuperficieVista(s, try DocumentoRevelado.neutro().fijando("light.exposure", 0.4))
    } catch { exige(false, "\(error)") }
    comprobarVistaRecorte()
    comprobarGeometria()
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
        exige(grupos.count == 22 && grupos.first?.id == "profile" && grupos.first?.nombre == "Perfil", "la lista de grupos: \(grupos.prefix(2))")
        exige(grupos.filter { !$0.porDefecto }.map(\.id) == ["crop", "masks", "spots", "redEye", "lensBlur"],
              "los que no se marcan por defecto: \(grupos.filter { !$0.porDefecto }.map(\.id))")
        let neutro = try DocumentoRevelado.neutro()
        let origen = try neutro.fijando("light.exposure", 1).fijando("color.saturation", 30)
        let p = try neutro.pegando(origen, grupos: ["color"])
        let (sat, exp) = (try p.documento.valor("color.saturation"), try p.documento.valor("light.exposure"))
        exige(!p.conversionSinPegar && sat == 30 && exp == 0, "pegar «Color»: saturación \(sat), exposición \(exp)")
        let negativo = try origen.conMaterial("negative_bw")
        let q = try neutro.pegando(negativo, grupos: ["negative", "light"])
        let expQ = try q.documento.valor("light.exposure")
        exige(q.conversionSinPegar && q.documento.material == "digital" && expQ == 1,
              "la conversión de un negativo a un digital: \(q.conversionSinPegar) \(q.documento.material)")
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
              && c.enfoque == "none" && c.metadatos == "all" && !c.quitarUbicacion && c.derechos == nil, "la primera de fábrica: \(c)")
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
        exige(conDerechos.derechos?.contains("© CedarLabs") == true && derechosVuelta == conDerechos,
              "los derechos, tal cual: \(conDerechos.derechos ?? "-")")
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
        let juegos: [[String]] = [["color", "light"], ["negative"], ["profile", "treatment", "grain"], ids, ["masks", "crop"]]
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
        exige(nota == "Sin corrección vertical: hay pocas líneas rectas. En su lugar, se niveló la foto.", "nota: \(nota ?? "ninguna")")
        exige(try pv.vistaRecorte(ancho: 1800, alto: 1200).perspectiva == "vertical", "el modo no quedó en el documento")
        let (po, sinNota) = try s.perspectiva(pv, modo: "off")
        let modoOff = try po.vistaRecorte(ancho: 1800, alto: 1200).perspectiva
        exige(sinNota == nil && modoOff == "off", "«Sin corrección»: \(sinNota ?? "") \(modoOff)")
        do {
            _ = try s.perspectiva(neutro, modo: "torcida")
            exige(false, "se aceptó un modo desconocido")
        } catch let e as CedarError { exige(e.mensaje.contains("geometry.upright"), "«\(e.mensaje)»") }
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
        // El inspector enseña «Geometría» con sus siete deslizadores, por el recorte, y los cinco modos de la perspectiva.
        let sec = try SeccionInspector.de(material: "digital").first { $0.id == "geometria" }
        exige(sec?.porElRecorte == true && sec?.controles.count == 7, "«Geometría»: \(sec?.controles.map(\.id) ?? [])")
        exige(sec?.perspectiva?.map(\.id) == ["off", "auto", "level", "vertical", "full"], "modos: \(sec?.perspectiva?.map(\.id) ?? [])")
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
