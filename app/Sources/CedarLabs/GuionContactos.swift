import CedarKit
import CoreGraphics
import Foundation
import PDFKit

/// La hoja de contactos de un carrete (T077, 24-dic) por la app: el orden, los números y los datos salen de la biblioteca; una
/// foto cuyo original no está deja su hueco y se dice; cancelar no deja ningún PDF.
extension Guion {
    func hojaDeContactosT077(_ m: Modelo) async {
        guard let b = m.biblioteca, m.fotos.count >= 3 else { return exige(false, "contactos: sin biblioteca o sin fotos") }
        let fm = FileManager.default, a4 = CGSize(width: 595.28, height: 841.89)
        let tres = Array(m.fotos.prefix(3)), carpeta = dir.appendingPathComponent("t077")
        try? fm.removeItem(at: carpeta)
        try? fm.createDirectory(at: carpeta, withIntermediateDirectories: true)
        let antes = tres.map { ($0.id, $0.roll_id, $0.number) }
        let rollo: Carrete
        do {
            rollo = try b.crearCarrete(DatosCarrete(name: "Contactos: uno/dos", manufacturer: "Ilford", emulsion: "HP5 Plus", iso_nominal: 400, iso_exposed: 800))
            // Al revés de como se importaron: en la hoja manda el número.
            for (f, n) in zip(tres, [30, 7, 2]) { _ = try b.colocar(foto: f.id, carrete: rollo.id, numero: Int64(n)) }
        } catch { return exige(false, "contactos: \(error)") }
        m.recargarBiblioteca()
        defer {
            for (id, r, n) in antes { _ = try? b.colocar(foto: id, carrete: r, numero: n) }
            m.borrarCarrete(rollo)
        }
        let fotos = m.fotos(deCarrete: rollo.id)
        exige(fotos.map(\.number) == [2, 7, 30], "contactos: el orden \(fotos.map(\.number))")
        await m.seleccionar(fotos[0].id)
        _ = await esperar(tope: 5) { m.seleccion == fotos[0].id && m.editada != nil }
        let pedida = m.fotosDeLaHojaDeContactos
        exige(pedida?.fotos.map(\.id) == fotos.map(\.id) && pedida?.titulo == "Contactos: uno/dos", "contactos: del menú sale \(pedida?.titulo ?? "nada")")
        let archivo = NSApp.mainMenu?.items.first { $0.submenu?.items.contains { $0.title == "Exportar…" } == true }?.title ?? "-"
        let enMenu = await esperar(tope: 5) { self.activaEnMenus([archivo, "Hoja de contactos del carrete…"]) == true } != nil
        exige(enMenu, "contactos: la orden del menú no está o no se puede usar")

        func numeros(_ p: PDFPage?, _ formas: [CGSize?]) -> [String] {
            HojaContactos.casillas(formas, papel: a4).map { p?.selection(for: $0.pie)?.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "" }
        }
        let destino = carpeta.appendingPathComponent("hoja.pdf")
        let salio = await m.hacerHojaDeContactos(fotos, titulo: pedida?.titulo ?? "", datos: pedida?.datos ?? "", en: destino, papel: a4)
        let doc = PDFDocument(url: destino), texto = doc?.string ?? ""
        exige(salio && m.aviso == nil && doc?.pageCount == 1, "contactos: no salió la hoja: \(m.aviso ?? "sin aviso")")
        exige(["Contactos: uno/dos", "Ilford HP5 Plus", "expuesta a 800"].allSatisfy(texto.contains), "contactos: la cabecera «\(texto)»")
        let nums = numeros(doc?.page(at: 0), fotos.map { CGSize(width: $0.width, height: $0.height) })
        exige(nums == ["2", "7", "30"], "contactos: los números \(nums)")

        // Sin el original de la segunda: su hueco, con su número, y se dice cuál falta.
        let segundo = URL(fileURLWithPath: fotos[1].path), aparte = carpeta.appendingPathComponent("aparte.\(segundo.pathExtension)")
        do { try fm.moveItem(at: segundo, to: aparte) } catch { exige(false, "contactos: \(error)") }
        let conHueco = await m.hacerHojaDeContactos(fotos, titulo: "Con hueco", datos: "", en: destino, papel: a4)
        do { try fm.moveItem(at: aparte, to: segundo) } catch { exige(false, "contactos: no volvió el original: \(error)") }
        let hueco = PDFDocument(url: destino)?.string ?? ""
        exige(conHueco && hueco.contains("No se pudo revelar") && hueco.contains("7") && m.aviso?.contains(fotos[1].nombre) == true,
              "contactos: el hueco «\(hueco)», el aviso «\(m.aviso ?? "ninguno")»")
        await cerrarAviso(m)

        // Cancelar por su botón: ningún PDF, y ni rastro de lo revelado.
        let cancelada = carpeta.appendingPathComponent("cancelada.pdf")
        let tarea = Task { await m.hacerHojaDeContactos((0..<60).map { fotos[$0 % 3] }, titulo: "Cancelada", datos: "", en: cancelada, papel: a4) }
        _ = await esperar(tope: 5) { m.lote != nil }
        let letrero = m.lote?.texto(hechas: 0) ?? ""
        let boton = pulsar("Cancelar la exportación", en: ventanaApp) { m.cancelarLote() }
        let hecha = await tarea.value
        let temporales = ((try? fm.contentsOfDirectory(atPath: fm.temporaryDirectory.path)) ?? []).filter { $0.hasPrefix("contactos-") }
        exige(!hecha && !fm.fileExists(atPath: cancelada.path) && temporales.isEmpty && m.lote == nil,
              "contactos: cancelada pero salió \(hecha), PDF \(fm.fileExists(atPath: cancelada.path)), quedan \(temporales)")
        exige(letrero == "Revelando 0 de 60 para la hoja de contactos", "contactos: el letrero «\(letrero)»")
        if m.aviso != nil { await cerrarAviso(m) }
        paso("hoja_de_contactos_t077", ["numeros": nums, "por_boton": boton, "en_menu": enMenu])
    }
}
