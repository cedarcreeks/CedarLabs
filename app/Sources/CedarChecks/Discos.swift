import CedarKit
import Foundation

/// Las que faltan, en los demás discos (T101). Aquí los discos son carpetas; con uno de verdad, el ensayo `discos`.
func comprobarOtrosDiscos(_ fixtures: URL) {
    seccion("las que faltan, en los demás discos (T101)")
    for (ruta, raiz, resto) in [("/Volumes/FOTOS/2026/a.jpg", "/Volumes/FOTOS", "2026/a.jpg"), ("/Volumes/FOTOS 1/a b/c.tif", "/Volumes/FOTOS 1", "a b/c.tif"),
                                ("/Users/x/Pictures/a.jpg", "/", "Users/x/Pictures/a.jpg"), ("/a.jpg", "/", "a.jpg"), ("/Volumes//FOTOS//a.jpg", "/Volumes/FOTOS", "a.jpg")] {
        let p = OriginalesQueFaltan.partida(ruta)
        exige(p?.raiz == raiz && p?.resto == resto, "«\(ruta)» se parte en \(String(describing: p))")
    }
    for r in ["", "/", "a.jpg", "/Volumes", "/Volumes/FOTOS", "/Volumes/FOTOS/"] { exige(OriginalesQueFaltan.partida(r) == nil, "«\(r)» se parte en \(String(describing: OriginalesQueFaltan.partida(r)))") }
    exige(OriginalesQueFaltan.discos().contains { $0.standardizedFileURL.path == "/" }, "el disco del Mac no está entre los discos: \(OriginalesQueFaltan.discos())")

    let fm = FileManager.default, d = fm.temporaryDirectory.appendingPathComponent("t101-\(getpid())")
    defer { try? fm.removeItem(at: d) }
    do {
        try fm.createDirectory(at: d, withIntermediateDirectories: true)
        let base = try Data(contentsOf: fixtures.appendingPathComponent("srgb_q90.jpg"))
        func contenido(_ k: Int) -> Data { base + Data(String(format: "%08d", k).utf8) }
        let nombres = ["A", "B", "C", "D"], discos = nombres.map { d.appendingPathComponent($0) }
        func en(_ disco: Int, _ resto: String) -> URL { discos[disco].appendingPathComponent(resto) }
        func pon(_ u: URL, _ datos: Data) throws {
            try fm.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
            try datos.write(to: u)
        }
        /// Una ruta de estos «discos», partida como una de `/Volumes`.
        @Sendable func partida(_ r: String) -> (raiz: String, resto: String)? {
            guard let i = r.range(of: "/t101-\(getpid())/") else { return nil }
            let p = r[i.upperBound...].split(separator: "/", maxSplits: 1)
            return p.count == 2 ? (d.appendingPathComponent(String(p[0])).standardizedFileURL.path, String(p[1])) : nil
        }
        let b = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path)
        var ids: [Int64] = []
        for k in 0..<7 {
            try pon(en(0, "fotos/\(k).jpg"), contenido(k))
            ids.append(try b.anadir(try SesionMotor(ruta: en(0, "fotos/\(k).jpg").path)).id)
        }
        // Una que está bien, en B: su fichero no es de nadie más, aunque su ruta y su contenido valgan para la 6.
        try pon(en(1, "fotos/6.jpg"), contenido(6_006))
        ids.append(try b.anadir(try SesionMotor(ruta: en(1, "fotos/6.jpg").path)).id)

        // El disco A se va. 0, en B. 1, en B con otro contenido y en C la buena. 2, en B y en C. 3, sólo con otro tamaño. 4, en otra
        // carpeta. 5, en B sin permiso y en C la buena. 6, sólo la de la otra foto.
        try fm.moveItem(at: discos[0], to: d.appendingPathComponent("fuera"))
        try pon(en(1, "fotos/0.jpg"), contenido(0))
        try pon(en(1, "fotos/1.jpg"), contenido(1_001)); try pon(en(2, "fotos/1.jpg"), contenido(1))
        try pon(en(1, "fotos/2.jpg"), contenido(2)); try pon(en(2, "fotos/2.jpg"), contenido(2))
        try pon(en(1, "fotos/3.jpg"), contenido(3) + Data([0]))
        try pon(en(1, "otras/4.jpg"), contenido(4))
        try pon(en(1, "fotos/5.jpg"), contenido(5)); try pon(en(2, "fotos/5.jpg"), contenido(5))
        try fm.setAttributes([.posixPermissions: 0], ofItemAtPath: en(1, "fotos/5.jpg").path)
        try fm.createDirectory(at: en(2, "fotos/3.jpg"), withIntermediateDirectories: true)  // una carpeta con su nombre

        let fechas = { () throws -> [String: Date] in
            var h: [String: Date] = [:]
            for case let u as URL in fm.enumerator(at: d, includingPropertiesForKeys: nil)! where u.pathExtension == "jpg" { h[u.path] = try fm.attributesOfItem(atPath: u.path)[.modificationDate] as? Date }
            return h
        }
        let antes = try b.fotos(), ficheros = try fechas(), faltan = antes.filter { OriginalesQueFaltan.faltan([$0]).count == 1 }
        exige(faltan.map(\.id) == Array(ids[0..<7]), "faltan \(faltan.map(\.nombre))")
        var preguntas = 0
        let parada = OriginalesQueFaltan.buscar(faltan, enDiscos: discos, biblioteca: b, partida: partida, parar: { preguntas += 1; return true })
        exige(try parada.parada && preguntas == 1 && parada.encontradas.isEmpty && b.fotos() == antes, "parada, encontró \(parada.encontradas.count)")

        let r = OriginalesQueFaltan.buscar(faltan, enDiscos: discos, biblioteca: b, partida: partida)
        let ahora = Dictionary(uniqueKeysWithValues: try b.fotos().map { ($0.id, $0.path) })
        func es(_ k: Int, _ u: URL?) {
            let quiere = u?.path ?? antes.first { $0.id == ids[k] }!.path
            exige((ahora[ids[k]]! as NSString).resolvingSymlinksInPath == (quiere as NSString).resolvingSymlinksInPath, "la \(k) está en \(ahora[ids[k]]!), y es \(quiere)")
        }
        es(0, en(1, "fotos/0.jpg")); es(1, en(2, "fotos/1.jpg")); es(2, en(1, "fotos/2.jpg")); es(3, nil); es(4, nil); es(5, en(2, "fotos/5.jpg")); es(6, nil); es(7, nil)
        exige(r.encontradas.map(\.id) == [0, 1, 2, 5].map { ids[$0] }, "encontradas \(r.encontradas.map(\.nombre))")
        exige(r.ilegibles.count == 1 && r.ilegibles[0].hasSuffix("B/fotos/5.jpg"), "sin abrir: \(r.ilegibles)")
        exige(r.leidos == 7, "leyó \(r.leidos): los que miden lo mismo, y ninguno más tras encontrarla")
        exige(try fechas() == ficheros, "buscar cambió un fichero")
        for k in [0, 1, 2, 5] { exige(try b.comprobar(foto: ids[k]) == .intacto, "la \(k) no es la suya") }

        let dicho = r.resumen(faltan: faltan, enDiscos: ["B", "C"])
        exige(dicho.hasPrefix("Encontradas 4 de 7. Siguen faltando: 3.jpg, 4.jpg, 6.jpg. Si cambiaron de carpeta") && dicho.contains("5.jpg"), "dice «\(dicho)»")
        let nada = OriginalesQueFaltan.buscar(faltan.filter { $0.id == ids[4] }, enDiscos: discos, biblioteca: b, partida: partida)
        exige(nada.resumen(faltan: [faltan[4]], enDiscos: ["B", "C"]).hasPrefix("No está en su misma carpeta en «B», «C»: 4.jpg."), "dice «\(nada.resumen(faltan: [faltan[4]], enDiscos: ["B", "C"]))»")
        var una = BusquedaOriginales()
        una.encontradas = [r.encontradas[0]]
        exige(una.resumen(faltan: [faltan[0]], enDiscos: ["B"]).hasPrefix("Encontrada en /") && una.resumen(faltan: [faltan[0]], enDiscos: ["B"]).hasSuffix("B/fotos."), "dice «\(una.resumen(faltan: [faltan[0]], enDiscos: ["B"]))»")

        una.encontradas = Array(r.encontradas.prefix(2))
        exige(una.resumen(faltan: Array(faltan.prefix(2)), enDiscos: ["B"]) == "Encontradas las 2 en los demás discos.", "dice «\(una.resumen(faltan: Array(faltan.prefix(2)), enDiscos: ["B"]))»")

        // Si su disco ha vuelto entretanto, está donde estaba.
        try pon(en(0, "fotos/4.jpg"), contenido(4))
        let vuelta = OriginalesQueFaltan.buscar([faltan[4]], enDiscos: discos, biblioteca: b, partida: partida)
        exige(vuelta.encontradas.map(\.path) == [faltan[4].path], "con su disco de vuelta: \(vuelta.encontradas.map(\.path))")

        // D5: 5.000 que faltan y tres discos sin ellas.
        let muchas = (0..<5_000).map { foto(Int64($0) + 10_000, ruta: "/Volumes/NO ESTÁ/2026/\($0).jpg") }
        var n = BusquedaOriginales()
        let t = ContinuousClock().measure { n = OriginalesQueFaltan.buscar(muchas, enDiscos: Array(discos[1...]), biblioteca: b) }
        let ms = Double(t.components.attoseconds) / 1e15 + Double(t.components.seconds) * 1000
        print(String(format: "  5.000 en tres discos sin ellas: %.0f ms", ms))
        exige(n.leidos == 0 && n.encontradas.isEmpty && ms < 1_000, "5.000 en tres discos: \(ms) ms, \(n.leidos) leídos")
    } catch { exige(false, "los demás discos: \(error)") }
}
