import CedarKit
import Foundation

func foto(_ id: Int64, carrete: Int64? = nil, numero: Int64? = nil, marca: Marca = .ninguna, estrellas: Int = 0, ruta: String? = nil) -> Foto {
    var o: [String: Any] = ["id": id, "versions": 0, "flag": marca.rawValue, "rating": estrellas, "photo": [
        "id": id, "path": ruta ?? "/x/\(id).jpg", "file_bytes": 1, "sha256": "aa", "width": 6240, "height": 4160, "channels": 3, "bits": 8,
        "format": "jpeg", "color_source": "srgb", "added_at": 7] as [String: Any]]
    if let carrete { o["roll_id"] = carrete }
    if let numero { o["number"] = numero }
    return try! JSONDecoder().decode(Foto.self, from: JSONSerialization.data(withJSONObject: o))
}

/// T082, Q8 y Q5: a dónde se va al quitar, al azar contra su definición; y lo que se dice de las que vuelven cambiadas.
func comprobarQuitar() {
    seccion("quitar fotos (T082): a cuál se pasa, al azar contra su definición, y lo que se dice al devolverlas")
    var g = SystemRandomNumberGenerator()
    var rota: String?, idas = 0, siguientes = 0, anteriores = 0, ninguna = 0
    for _ in 0..<4_000 {
        let n = Int.random(in: 1...14, using: &g)
        let orden = (1...n).map { foto(Int64($0), marca: Marca.allCases[Int.random(in: 0..<3, using: &g)], estrellas: Int.random(in: 0...5, using: &g)) }.shuffled(using: &g)
        let filtro = [FiltroFotos(), FiltroFotos(marcas: [.buena]), FiltroFotos(marcas: [.buena, .ninguna], estrellas: 2)][Int.random(in: 0..<3, using: &g)]
        let activa = orden.randomElement(using: &g)!.id
        var elegidas = Set(orden.filter { _ in Int.random(in: 0..<3, using: &g) == 0 }.map(\.id))
        elegidas.insert(activa)
        let quitadas = Bool.random(using: &g) ? elegidas : Set(orden.filter { _ in Bool.random(using: &g) }.map(\.id))
        let e = Eleccion(activa: activa, elegidas: elegidas).alQuitar(quitadas, orden: orden, filtro: filtro)
        // Por su definición: recorrer desde la activa hacia delante, y si no, hacia atrás.
        var quiere: Int64? = activa
        if quitadas.contains(activa) {
            idas += 1
            let i = orden.firstIndex { $0.id == activa }!
            quiere = nil
            for k in Array(i..<n) + Array((0..<i).reversed()) where quiere == nil {
                let f = orden[k]
                let marca = filtro.marcas.isEmpty || filtro.marcas.contains(f.flag)
                if marca, f.rating >= filtro.estrellas, !quitadas.contains(f.id) { quiere = f.id; if k > i { siguientes += 1 } else { anteriores += 1 } }
            }
            if quiere == nil { ninguna += 1 }
        }
        let bien = e.activa == quiere && e.elegidas.isDisjoint(with: quitadas) && (quiere.map(e.elegidas.contains) ?? true)
            && e.elegidas.subtracting(elegidas).isSubset(of: Set([quiere].compactMap { $0 }))
        if !bien, rota == nil { rota = "de \(activa) y \(elegidas), al quitar \(quitadas) queda \(e), y la activa es \(String(describing: quiere))" }
    }
    exige(rota == nil, rota ?? "")
    exige(siguientes > 200 && anteriores > 200 && ninguna > 200, "el azar no llegó: \(idas) idas, \(siguientes) a la siguiente, \(anteriores) a la anterior, \(ninguna) a ninguna")

    let antes = [foto(1, carrete: 7, numero: 3), foto(2, carrete: 7, numero: 4), foto(3), foto(4, carrete: 8, numero: 1)]
    exige(avisoAlDevolver(antes: antes, ahora: antes, seguian: [1, 2], siguen: [1, 2]) == nil, "todo igual, y avisa")
    exige(avisoAlDevolver(antes: antes, ahora: antes, seguian: [1], siguen: [1, 2]) == nil, "seguir ahora no es perder nada")
    let a = avisoAlDevolver(antes: antes, ahora: [foto(1, carrete: 7, numero: 9), foto(2, carrete: 7, numero: 4), foto(3), foto(4)], seguian: [1, 2, 4], siguen: [1])
    exige(a == "Su carrete ya no está, y quedan sueltas: 4.jpg. Otra foto tiene ya su número, y cambian: 1.jpg (del 3 al 9). Su carrete ya comparte otra interpretación, y siguen con la que tenían: 2.jpg.",
          "al devolver dice «\(a ?? "nada")»")
}

/// T082, Q1, Q6, Q7 y Q9: con ficheros de verdad. Unas fotos cambian de sitio y de nombre (dos, el nombre de otra) entre miles de
/// ficheros, con señuelos del mismo tamaño y otros que no se pueden abrir: si el que busca abriera uno que no mide lo mismo, se vería.
func comprobarOriginalesQueFaltan() {
    seccion("los originales que faltan (T082): se encuentran por su contenido entre miles de ficheros, y sólo se leen los de su tamaño")
    let fm = FileManager.default, d = tmp.appendingPathComponent("t082"), fotos = d.appendingPathComponent("fotos"), disco = d.appendingPathComponent("disco nuevo ñ")
    defer { try? fm.removeItem(at: d) }
    do {
        for u in [fotos, disco] { try fm.createDirectory(at: u, withIntermediateDirectories: true) }
        let base = try Data(contentsOf: fixtures.appendingPathComponent("srgb_q90.jpg"))
        /// La misma imagen con otra cola: se abre igual, mide lo mismo y es otro fichero.
        func contenido(_ k: Int, cola: Int = 8) -> Data { base + Data(String(format: "%0\(cola)d", k).utf8) }
        let b = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path)
        var ids: [Int64] = []
        for k in 0..<16 {
            let u = fotos.appendingPathComponent("f\(k).jpg")
            try contenido(k, cola: k < 12 ? 8 : 20 + k).write(to: u)
            ids.append(try b.anadir(try SesionMotor(ruta: u.path)).id)
        }
        exige(OriginalesQueFaltan.faltan(try b.fotos()).isEmpty, "recién importadas, faltan")

        // Se mueven 0…9, 12 y 13; la 10 se borra (de verdad no está); 11, 14 y 15 siguen en su sitio. La 0 y la 1 se cambian el nombre.
        func enDisco(_ k: Int) -> URL {
            let nombre = k == 0 ? "F1.JPG" : k == 1 ? "f0.jpg" : k % 3 == 0 ? "renombrada \(k).jpg" : "f\(k).jpg"
            return disco.appendingPathComponent("a\(k % 4)/b\(k % 2)").appendingPathComponent(nombre)
        }
        let movidas = Array(0..<10) + [12, 13]
        for k in movidas {
            try fm.createDirectory(at: enDisco(k).deletingLastPathComponent(), withIntermediateDirectories: true)
            try fm.moveItem(at: fotos.appendingPathComponent("f\(k).jpg"), to: enDisco(k))
        }
        try fm.removeItem(at: fotos.appendingPathComponent("f10.jpg"))
        // Señuelos: 60 del mismo tamaño con otro contenido (uno se llama como la borrada), una copia de la 11 (que no falta), y 3.000
        // de otro tamaño que no se pueden abrir.
        for k in 0..<60 { try contenido(1_000 + k).write(to: disco.appendingPathComponent(k == 0 ? "f10.jpg" : "a\(k % 4)/señuelo \(k).jpg")) }
        try contenido(11).write(to: disco.appendingPathComponent("copia de la 11.jpg"))
        for k in 0..<30 { try fm.createDirectory(at: disco.appendingPathComponent("otros/\(k)"), withIntermediateDirectories: true) }
        var creados = 0
        for k in 0..<3_000 {
            let u = disco.appendingPathComponent("otros/\(k % 30)/\(k).jpg")
            if fm.createFile(atPath: u.path, contents: Data(repeating: UInt8(k % 251), count: 1 + k % 90), attributes: [.posixPermissions: 0]) { creados += 1 }
        }
        exige(creados == 3_000, "sólo se crearon \(creados) ficheros")
        // Uno del mismo tamaño que tampoco se puede abrir: se dice, una vez, y se sigue.
        let cerrado = disco.appendingPathComponent("a0/cerrado.jpg")
        try contenido(5_000).write(to: cerrado)
        try fm.setAttributes([.posixPermissions: 0], ofItemAtPath: cerrado.path)

        func huellas() throws -> [String: String] {
            var h: [String: String] = [:]
            for case let u as URL in fm.enumerator(at: d, includingPropertiesForKeys: nil)! where !u.lastPathComponent.hasPrefix("b.sqlite") {
                let a = try fm.attributesOfItem(atPath: u.path)
                if a[.type] as? FileAttributeType == .typeRegular {
                    h[u.path] = "\(a[.size]!) \(a[.modificationDate]!) \((try? Data(contentsOf: u))?.hashValue ?? 0)"
                }
            }
            return h
        }
        let ficheros = try huellas(), antes = try b.fotos()
        let faltan = OriginalesQueFaltan.faltan(antes), quiereFaltar = Set((movidas + [10]).map { ids[$0] })
        exige(faltan == quiereFaltar, "faltan \(faltan.sorted()), y son \(quiereFaltar.sorted())")
        let buscadas = antes.filter { faltan.contains($0.id) }

        // Parar: no se cambia nada más, y lo dice.
        var preguntas = 0
        let parada = OriginalesQueFaltan.buscar(buscadas, en: disco, biblioteca: b, parar: { preguntas += 1; return preguntas > 50 })
        let igual = try b.fotos() == antes
        exige(parada.parada && parada.encontradas.isEmpty && igual, "parada a los 50: \(parada.encontradas.count) encontradas")

        var avances: [Int] = []
        let r = OriginalesQueFaltan.buscar(buscadas, en: disco, biblioteca: b, avance: { avances.append($0) })
        let ahora = Dictionary(uniqueKeysWithValues: try b.fotos().map { ($0.id, $0) })
        for k in 0..<16 {
            let ruta = movidas.contains(k) ? enDisco(k).path : fotos.appendingPathComponent("f\(k).jpg").path
            let es = ahora[ids[k]]!.path
            exige((es as NSString).resolvingSymlinksInPath == (ruta as NSString).resolvingSymlinksInPath, "la \(k) está en \(es), y es \(ruta)")
            if k != 10 { exige(try b.comprobar(foto: ids[k]) == .intacto, "la \(k) no es la suya") }
        }
        let total = 3_000 + 60 + 1 + 1 + movidas.count
        exige(Set(r.encontradas.map(\.id)) == Set(movidas.map { ids[$0] }) && !r.parada, "encontradas \(r.encontradas.map(\.id))")
        exige(r.vistos == total && avances.last == total && avances.count > 5 && avances == avances.sorted(), "vio \(r.vistos) de \(total); avances \(avances)")
        exige(r.leidos == 60 + 1 + 1 + movidas.count, "leyó \(r.leidos): sólo los que miden lo mismo, una vez cada uno")
        exige(r.ilegibles.count == 1 && r.ilegibles[0].hasSuffix("a0/cerrado.jpg"), "sin abrir: \(r.ilegibles.prefix(3)) de \(r.ilegibles.count)")
        exige(try huellas() == ficheros, "buscar cambió un fichero")
        let dicho = r.resumen(faltan: buscadas, en: "disco nuevo")
        exige(dicho.hasPrefix("Encontradas 12 de 13 en «disco nuevo». Siguen faltando: f10.jpg. Se han mirado \(total) ficheros") && dicho.contains("cerrado.jpg"), "dice «\(dicho)»")

        // Otra vez: sólo queda la borrada, y las que ya están en su sitio no se mueven a una copia.
        let otra = OriginalesQueFaltan.buscar(try b.fotos().filter { OriginalesQueFaltan.faltan([$0]).count == 1 }, en: disco, biblioteca: b)
        exige(otra.encontradas.isEmpty && otra.leidos == r.leidos - 2, "la segunda vez encontró \(otra.encontradas.map(\.nombre)) y leyó \(otra.leidos)")
        exige(OriginalesQueFaltan.buscar(buscadas, en: disco.appendingPathComponent("no está"), biblioteca: b).encontradas.isEmpty, "en una carpeta que no existe")

        // La que se llama igual (sin mirar mayúsculas) es la primera que se lee, aunque haya 60 de su tamaño y una copia suya con otro
        // nombre; y encontrada, no se lee nada más.
        let once = disco.appendingPathComponent("otros/7/F11.JPG")
        try fm.moveItem(at: fotos.appendingPathComponent("f11.jpg"), to: once)
        let esa = try b.fotos().filter { $0.id == ids[11] }
        let una = OriginalesQueFaltan.buscar(esa, en: disco, biblioteca: b)
        exige(una.leidos == 1 && una.encontradas.map(\.id) == [ids[11]] && una.encontradas[0].path.hasSuffix("otros/7/F11.JPG"), "por su nombre leyó \(una.leidos) y encontró \(una.encontradas.map(\.path))")
        exige(una.resumen(faltan: una.encontradas, en: "x") == "Encontrada en «x».", "dice «\(una.resumen(faltan: una.encontradas, en: "x"))»")

        // Parar cuando ya se está leyendo: lo encontrado se queda, y no se lee más.
        try fm.moveItem(at: once, to: disco.appendingPathComponent("zz sin su nombre.jpg"))
        preguntas = 0
        let aLaVista = fm.enumerator(at: disco, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles, .skipsPackageDescendants])!.allObjects.count
        let aMedias = OriginalesQueFaltan.buscar(esa, en: disco, biblioteca: b, parar: { preguntas += 1; return preguntas > aLaVista + 5 })
        exige(aMedias.parada && aMedias.leidos == 5, "parada al leer: \(aMedias.leidos) leídos, parada \(aMedias.parada)")
        exige(aMedias.resumen(faltan: esa, en: "x") .hasPrefix("No está en «x»: f11.jpg. La búsqueda se paró antes de acabar."), "dice «\(aMedias.resumen(faltan: esa, en: "x"))»")

        // Quitar y devolver por la biblioteca de verdad: todas o ninguna, y sin tocar un fichero.
        let dos = [ids[3], ids[11]], listado = try b.fotos(), conTodo = try huellas()
        do { try b.quitar(fotos: dos + [9_999]); exige(false, "quitó una que no existe") } catch { exige("\(error)".contains("9999"), "el error no dice cuál: \(error)") }
        exige(try b.fotos() == listado, "quitó alguna")
        try b.quitar(fotos: dos)
        exige(try b.fotos().map(\.id) == listado.map(\.id).filter { !dos.contains($0) }, "no quitó esas dos")
        exige(try b.devolver(fotos: dos).map(\.id) == dos && b.fotos() == listado, "no volvieron como estaban")
        exige(try huellas() == conTodo, "quitar cambió un fichero")
    } catch { exige(false, "\(error)") }

    // Q9: mirar 5.000 fotos es barato, y va fuera del hilo de la ventana.
    let muchas = (0..<5_000).map { foto(Int64($0), ruta: $0 % 2 == 0 ? fixtures.appendingPathComponent("srgb_q90.jpg").path : "/no/está/\($0).jpg") }
    var n = 0
    let t = ContinuousClock().measure { n = OriginalesQueFaltan.faltan(muchas).count }
    let ms = Double(t.components.attoseconds) / 1e15 + Double(t.components.seconds) * 1000
    print(String(format: "  mirar si están 5.000 originales: %.0f ms", ms))
    exige(n == 2_500 && ms < 1_000, "faltan \(n) de 5.000 en \(ms) ms")
}
