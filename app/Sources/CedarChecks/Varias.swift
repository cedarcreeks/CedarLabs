import CedarKit
import Foundation

/// T085: sumar a varias fotos, igualar su exposición y leer los datos de la toma, por CedarKit. Que las cuentas sean las de Lightcraft
/// lo juzga el motor (`tests/varias.rs`); aquí, lo que pide y dice la app, y cuánto tarda con un carrete.
func comprobarVarias() {
    seccion("varias fotos (T085): sumar, igualar y lo que se dice")
    do {
        let lista = try ControlSumable.todos()
        let enElInspector = try SeccionInspector.de(material: "digital").flatMap(\.controles)
        exige(lista.count == 10 && lista.allSatisfy { c in enElInspector.contains { $0.id == c.id && $0.nombre == c.nombre } }, "se suman \(lista.map(\.nombre))")
        let d = try DocumentoRevelado.neutro().fijando("light.exposure", 0.5)
        guard let exposicion = lista.first else { return }
        let r = try d.sumando(exposicion.id, exposicion.paso)
        exige(try abs(r.documento.valor("light.exposure") - 0.5 - 1.0 / 3.0) < 1e-8 && !r.tope, "+⅓ no deja medio paso y un tercio")
        exige(try d.sumando("light.exposure", 5) == FotoCambiada(documento: d.fijando("light.exposure", 5), tope: true), "al tope")
        exige(try d.sumando("light.exposure", 0).documento == d, "sumar nada cambia el documento")
        do { _ = try d.conMaterial("negative_bw").sumando("color.vibrance", 5); exige(false, "se suma intensidad a un B/N") } catch {
            exige(frase(error).contains("gris"), "la intensidad en un B/N dice «\(frase(error))»")
        }

        let t = try DatosDeLaToma.leer(ruta: fixtures.appendingPathComponent("meta_camara.jpg").path)
        exige(t.iso == 400 && t.f == 8 && abs((t.exposicion ?? 0) - 0.004) < 1e-9 && t.luz != nil, "los datos de la toma: \(t)")
        exige(try DatosDeLaToma.leer(ruta: fixtures.appendingPathComponent("gris_16.png").path).luz == nil, "un PNG sin datos dice la luz")
        guard let luz = t.luz else { return }
        let i = try DocumentoRevelado.neutro().igualando(luz: luz - 1.25, a: d, suLuz: luz)
        exige(try abs(i.documento.valor("light.exposure") - 1.75) < 1e-8 && !i.tope, "igualar no deja 1,75")
        do { _ = try d.conMaterial("negative_colour").igualando(luz: 1, a: d, suLuz: 1); exige(false, "se iguala un negativo") } catch {
            exige(frase(error).contains("negativo"), "igualar un negativo dice «\(frase(error))»")
        }
    } catch { exige(false, "varias: \(error)") }

    exige([-1, -1.0 / 3, 1.0 / 3, 1, 20].map(ControlSumable.etiqueta) == ["−1", "−⅓", "+⅓", "+1", "+20"], "etiquetas: \([-1, -1.0 / 3, 1.0 / 3, 1, 20].map(ControlSumable.etiqueta))")
    var s = ResumenDeVarias(nombre: "Exposición +⅓")
    exige(s.frase == "Exposición +⅓: no cambió ninguna" && s.detalle == nil, "«\(s.frase)»")
    s.cambiadas = 34
    exige(s.frase == "Exposición +⅓ en 34" && s.detalle == nil, "«\(s.frase)»")
    s.topes = ["a.tif", "b.tif"]
    s.fallos = ["su versión es de 0.1": ["c.tif"], "motivo": ["d.tif", "e.tif"]]
    exige(s.frase == "Exposición +⅓ en 34 · 2 al tope · 3 sin cambiar", "«\(s.frase)»")
    exige(s.detalle == "En el límite del deslizador: a.tif, b.tif.\nd.tif, e.tif: motivo.\nc.tif: su versión es de 0.1.", "«\(s.detalle ?? "-")»")

    // I6: un carrete de 36, leer, sumar y guardar, como lo hace la app en un clic.
    do {
        let d = FileManager.default.temporaryDirectory.appendingPathComponent("cedar_varias_\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: d) }
        let b = try BibliotecaMotor(ruta: d.appendingPathComponent("b.sqlite").path)
        let c = try b.crearCarrete(DatosCarrete(name: "36"))
        let original = try Data(contentsOf: fixtures.appendingPathComponent("srgb_q90.jpg"))
        for n in 1...36 {
            let f = d.appendingPathComponent("f\(n).jpg")
            // Distintas: la biblioteca reconoce una foto por su contenido.
            try (original + Data("\(n)".utf8)).write(to: f)
            _ = try b.colocar(foto: b.anadir(SesionMotor(ruta: f.path)).id, carrete: c.id, numero: Int64(n))
        }
        let fotos = try b.fotos()
        exige(fotos.count == 36, "el carrete de prueba tiene \(fotos.count)")
        for (i, f) in fotos.enumerated() { _ = try b.guardarAparte(try b.documentoInicial(foto: f.id).fijando("light.exposure", Double(i) / 10), en: f) }
        var tiempos: [Double] = []
        for _ in 0..<5 {
            let t = ContinuousClock.now
            for f in fotos {
                guard case let .proceso2(r)? = try b.documento(foto: f.id) else { return exige(false, "sin documento") }
                exige(try !b.guardarAparte(r.sumando("light.exposure", 1.0 / 3).documento, en: f), "sumar separa la foto de su carrete")
                _ = try b.versiones(foto: f.id)
            }
            tiempos.append(Double((ContinuousClock.now - t).components.attoseconds) / 1e18 + Double((ContinuousClock.now - t).components.seconds))
        }
        let peor = tiempos.max() ?? 9
        exige(peor < 0.3, "sumar en 36 tarda \(peor) s")
        let quedan = try fotos.map { f in guard case let .proceso2(r)? = try b.documento(foto: f.id) else { return -9.0 }; return try r.valor("light.exposure") }
        exige(zip(quedan, 0...).allSatisfy { abs($0 - min(5, Double($1) / 10 + 5.0 / 3)) < 1e-6 }, "cinco sumas dejan \(quedan)")
        print("  sumar en 36 fotos: \(tiempos.map { String(format: "%.0f ms", $0 * 1000) }.joined(separator: ", "))")
    } catch { exige(false, "varias, en la biblioteca: \(error)") }
}
