import CedarKit
import CoreGraphics
import Foundation

/// T083: apagar, encender y restablecer una sección por CedarKit. Que la foto sea la de la sección a cero lo juzga el motor
/// (`tests/secciones.rs`); aquí, que lo que pide la app sea eso y que lo que se dice al exportar sea verdad.
func comprobarSecciones() {
    seccion("secciones (T083): apagar, encender, restablecer y lo que se dice al exportar")
    do {
        let s = try SesionMotor(ruta: fixtures.appendingPathComponent("p3_16.tif").path)
        let (w, h) = (s.info.width, s.info.height)
        func foto(_ d: DocumentoRevelado) throws -> Data {
            guard let v = try s.revelar(d, ladoMayor: 256).dataProvider?.data as Data? else { throw CedarError(codigo: 99, mensaje: "sin píxeles") }
            return v
        }
        let neutro = try DocumentoRevelado.neutro()
        let d = try neutro.fijando("light.exposure", 0.7).fijando("light.contrast", 20).fijando("grain.amount", 40).fijando("geometry.rotate", 3)
        let e = try d.estadoSecciones()
        let deEstas = try SeccionInspector.de(material: "digital").map(\.id).filter { !["negativo", "perfil"].contains($0) }
        exige(Set(e.keys) == Set(deEstas), "se apagan \(e.keys.sorted()), y el inspector enseña \(deEstas.sorted())")
        exige(Set(e.filter(\.value.tocada).keys) == ["luz", "grano", "geometria"] && !e.values.contains(where: \.apagada), "tocadas: \(e.filter(\.value.tocada).keys.sorted())")
        for (id, suyos) in [("luz", ["light.exposure", "light.contrast"]), ("grano", ["grain.amount"]), ("geometria", ["geometry.rotate"])] {
            let off = try d.seccion(.apagar, id, ancho: w, alto: h), cero = try d.seccion(.restablecer, id, ancho: w, alto: h)
            let dice = try off.estadoSecciones()[id]
            exige(dice == EstadoSeccion(tocada: true, apagada: true), "\(id): apagada, dice \(dice as Any)")
            exige(off.conAlgoApagado && !cero.conAlgoApagado && !d.conAlgoApagado && Documento.proceso2(off).conAlgoApagado, "\(id): no se sabe si lleva algo apagado")
            exige(try suyos.allSatisfy { try off.valor($0) == d.valor($0) && cero.valor($0) == 0 }, "\(id): sus valores, apagada o a cero")
            exige(try foto(off) == foto(cero) && foto(off) != foto(d), "\(id): apagada no se ve como a cero")
            exige(try off.seccion(.encender, id, ancho: w, alto: h) == d, "\(id): encenderla no deja la foto como estaba")
            // Mover algo suyo la enciende; algo de otra, no.
            exige(try !off.fijando(suyos[0], 1).conAlgoApagado && off.fijando("color.vibrance", 5).conAlgoApagado, "\(id): mover un deslizador")
            exige(try DocumentoRevelado(json: off.json()) == off, "\(id): no se guarda igual")
        }
        for mala in ["perfil", "negativo", "luces"] {
            do { _ = try d.seccion(.apagar, mala, ancho: w, alto: h); exige(false, "se apaga «\(mala)»") } catch { exige("\(error)".contains(mala), "«\(mala)» dice \(error)") }
        }
        // Una máscara que se llame así no es una sección apagada.
        let m = try neutro.enmascarando("mask.add", #"{"kind": "linear", "name": "sections_off"}"#, elegida: nil, ancho: w, alto: h).documento
        exige(m.json().contains("sections_off") && !m.conAlgoApagado, "el nombre de una máscara cuenta como una sección apagada")
        exige(!Documento.proceso1(.neutro).conAlgoApagado, "0.1 no tiene secciones")
    } catch { exige(false, "secciones: \(error)") }

    exige(NotaDeApagadas.una([]) == nil && NotaDeApagadas.varias(0, de: 5) == nil, "sin nada apagado se dice algo")
    exige(NotaDeApagadas.una(["Luz"]) == "Se exporta sin «Luz»: está apagada en esta foto.", "\(NotaDeApagadas.una(["Luz"]) ?? "-")")
    exige(NotaDeApagadas.una(["Luz", "Color", "Grano"]) == "Se exporta sin «Luz», «Color» y «Grano»: están apagadas en esta foto.", "\(NotaDeApagadas.una(["Luz", "Color", "Grano"]) ?? "-")")
    exige(NotaDeApagadas.varias(1, de: 5) == "1 de las 5 lleva alguna sección apagada, y sale sin ella.", "\(NotaDeApagadas.varias(1, de: 5) ?? "-")")
    exige(NotaDeApagadas.varias(3, de: 5) == "3 de las 5 llevan alguna sección apagada, y salen sin ella.", "\(NotaDeApagadas.varias(3, de: 5) ?? "-")")
}
