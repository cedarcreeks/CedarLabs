import CedarKit
import Foundation

/// T090: una biblioteca dañada se dice con su propio error, y sus copias llegan a la app. Lo demás lo comprueba el motor.
func comprobarCopiasBiblioteca() {
    seccion("la biblioteca dañada (T090): se dice, y se recupera su copia")
    let carpeta = FileManager.default.temporaryDirectory.appendingPathComponent("t090-\(getpid())")
    defer { try? FileManager.default.removeItem(at: carpeta) }
    do {
        try FileManager.default.createDirectory(at: carpeta, withIntermediateDirectories: true)
        let foto = carpeta.appendingPathComponent("a.jpg"), fichero = carpeta.appendingPathComponent("biblioteca.sqlite")
        try (Data(contentsOf: fixtures.appendingPathComponent("srgb_q90.jpg")) + Data("t090".utf8)).write(to: foto)
        do {
            let b = try BibliotecaMotor(ruta: fichero.path)
            exige(try !BibliotecaMotor.copiarSiToca(fichero.path), "copias: una biblioteca vacía gasta una copia")
            _ = try b.anadir(try SesionMotor(ruta: foto.path))
            let hecha = try BibliotecaMotor.copiarSiToca(fichero.path)
            exige(hecha, "copias: no hay copia de hoy")
            let otra = try BibliotecaMotor.copiarSiToca(fichero.path)
            exige(!otra, "copias: dos el mismo día")
            try b.juntar()
        }
        let mitad = try Data(contentsOf: fichero).prefix(20_000)
        try mitad.write(to: fichero)
        do {
            _ = try BibliotecaMotor(ruta: fichero.path)
            exige(false, "copias: una biblioteca a medias se abre")
        } catch let e as CedarError {
            exige(e.tipo == .bibliotecaDanada && "\(e)".hasPrefix("la biblioteca está dañada"), "copias: a medias dice \(e.codigo) «\(e)»")
        }
        let copias = try BibliotecaMotor.copias(de: fichero.path)
        exige(copias.count == 1 && copias[0].photos == 1 && copias[0].titulo.hasSuffix(" · 1 foto"), "copias: \(copias)")
        guard let c = copias.first else { return }
        let aparte = try BibliotecaMotor.recuperar(c, en: fichero.path)
        exige(try aparte.map { try Data(contentsOf: URL(fileURLWithPath: $0)) } == mitad, "copias: la dañada no queda aparte tal cual")
        exige(try BibliotecaMotor(ruta: fichero.path).fotos().count == 1, "copias: la recuperada no trae su foto")
        let vacia = try BibliotecaMotor.empezarDeNuevo(en: fichero.path)
        exige(vacia != nil && vacia != aparte, "copias: empezar de nuevo no aparta la que había")
        exige(try BibliotecaMotor(ruta: fichero.path).fotos().isEmpty, "copias: empezar de nuevo no deja una vacía")
    } catch { exige(false, "copias: \(error)") }

    func titulo(_ when: String, _ n: Int) -> String? {
        let j = "{\"path\":\"/x\",\"when\":\"\(when)\",\"kind\":\"daily\",\"photos\":\(n),\"schema\":10}"
        return (try? JSONDecoder().decode(CopiaBiblioteca.self, from: Data(j.utf8)))?.titulo
    }
    exige(titulo("2026-12-24 09:05:03", 312) == "24 dic 2026, 9:05 · 312 fotos", "copias: \(titulo("2026-12-24 09:05:03", 312) ?? "-")")
    exige(titulo("2027-01-01 00:00:00", 1) == "1 ene 2027, 0:00 · 1 foto", "copias: \(titulo("2027-01-01 00:00:00", 1) ?? "-")")
    exige(titulo("algo raro", 0) == "algo raro · 0 fotos", "copias: una fecha rara")
}
