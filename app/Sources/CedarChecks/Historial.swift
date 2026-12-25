import CedarKit
import Foundation

/// T084: el historial por la biblioteca de verdad y como lo pide la app. Qué pasos quedan lo comprueba el motor contra un modelo.
func comprobarHistorial() {
    seccion("el historial de una foto (T084): cada paso con su nombre, volver a uno, y sigue al reabrir")
    let carpeta = FileManager.default.temporaryDirectory.appendingPathComponent("t084-\(getpid())")
    defer { try? FileManager.default.removeItem(at: carpeta) }
    do {
        try FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
        let foto = carpeta.appendingPathComponent("a.jpg"), ruta = carpeta.appendingPathComponent("b.sqlite").path
        try (Data(contentsOf: fixtures.appendingPathComponent("srgb_q90.jpg")) + Data("t084".utf8)).write(to: foto)
        var b = try BibliotecaMotor(ruta: ruta)
        let f = try b.anadir(try SesionMotor(ruta: foto.path))
        let inicial = try b.documentoInicial(foto: f.id)
        var docs: [Documento] = [.proceso2(inicial)]
        for (k, n) in ["Exposición", "Contraste", "Exposición"].enumerated() {
            let d = Documento.proceso2(try inicial.fijando("light.exposure", 0.25 * Double(k + 1)))
            try b.guardarAparte(d, en: f, paso: n)
            docs.append(d)
        }
        guard let v = try b.versiones(foto: f.id).first(where: \.current) else { return exige(false, "historial: sin versión") }
        func pasos() throws -> [PasoHistorial] { try b.historial(version: v.id) }
        let nombres = try pasos().map(\.name)
        exige(nombres == ["Al empezar", "Exposición", "Contraste", "Exposición"], "historial: \(nombres)")
        for (p, d) in zip(try pasos(), docs) {
            exige(try b.documentoDelPaso(version: v.id, p.seq) == d, "historial: el paso «\(p.name)» no trae su revelado")
        }
        // Volver al segundo: la lista no crece, y sigue así al reabrir.
        let segundo = try pasos()[1]
        try b.guardarAparte(try b.documentoDelPaso(version: v.id, segundo.seq), en: f, paso: "Volver")
        b = try BibliotecaMotor(ruta: ruta)
        let l = try pasos()
        exige(l.map(\.current) == [false, true, false, false], "historial: al reabrir, \(l)")
        exige(try b.documento(foto: f.id) == docs[1], "historial: la foto no está en el paso puesto")
        exige(Historial.vecino(l, -1)?.name == "Al empezar" && Historial.vecino(l, 1)?.name == "Contraste", "historial: los vecinos")
        exige(Historial.vecino(l, -2) == nil && Historial.vecino(l, 3) == nil && Historial.vecino([], 1) == nil, "historial: vecinos que no hay")
    } catch { exige(false, "historial: \(error)") }

    // Los toques seguidos de un control, en una fila; el puesto puede ser uno de en medio.
    func p(_ s: Int64, _ n: String, _ c: Bool = false, _ f: Bool = false) -> PasoHistorial { PasoHistorial(seq: s, name: n, created_at: 100 + s, current: c, follows: f) }
    let suelta = [p(1, "Al empezar"), p(2, "Exposición"), p(4, "Exposición", true, true), p(5, "Exposición", false, true), p(7, "Contraste"), p(8, "Exposición")]
    let filas = Historial.filas(suelta)
    exige(filas.map(\.titulo) == ["Al empezar", "Exposición ×3", "Contraste", "Exposición"], "historial: filas \(filas.map(\.titulo))")
    exige(filas.map(\.puesta) == [false, true, false, false] && filas.map(\.id) == [1, 2, 7, 8] && filas.map(\.ultimo.seq) == [1, 5, 7, 8], "historial: filas \(filas)")
    exige(filas.map(\.veces).reduce(0, +) == suelta.count && Historial.filas([]).isEmpty, "historial: filas que pierden pasos")
    exige(Historial.filas([p(3, "Exposición", true, true)]).map(\.titulo) == ["Exposición"], "historial: una racha sin su principio")

    var c = Calendar(identifier: .gregorian)
    c.timeZone = TimeZone(identifier: "Europe/Madrid")!
    func a(_ y: Int, _ m: Int, _ d: Int, _ h: Int, _ min: Int) -> Date { c.date(from: DateComponents(year: y, month: m, day: d, hour: h, minute: min))! }
    func texto(_ d: Date, _ ahora: Date) -> String {
        PasoHistorial(seq: 1, name: "x", created_at: Int64(d.timeIntervalSince1970), current: false).cuando(ahora: ahora, calendario: c)
    }
    let ahora = a(2027, 1, 1, 0, 5)
    exige(texto(a(2027, 1, 1, 0, 1), ahora) == "0:01", "historial: hoy, «\(texto(a(2027, 1, 1, 0, 1), ahora))»")
    exige(texto(a(2026, 12, 31, 23, 59), ahora) == "31 dic 2026", "historial: ayer, de otro año, «\(texto(a(2026, 12, 31, 23, 59), ahora))»")
    exige(texto(a(2027, 1, 31, 9, 0), a(2027, 3, 1, 9, 0)) == "31 ene", "historial: otro día, «\(texto(a(2027, 1, 31, 9, 0), a(2027, 3, 1, 9, 0)))»")
}
