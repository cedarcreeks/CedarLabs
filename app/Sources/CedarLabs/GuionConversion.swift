import AppKit
import CedarKit

/// Copiar la conversión de un negativo sin la medida de su escaneo (T095, DT136), por el menú y su hoja: por defecto la otra foto se
/// queda con su medida; marcándola, se lleva también ésa; y a una foto de otro material no va, y se dice cuál de las dos.
extension Guion {
    func conversionT095(_ m: Modelo) async {
        await conCopias(m, [("neg_a.tif", "negativo_bn_16.tif"), ("neg_b.tif", "p3_16.tif"), ("digital.jpg", "srgb_q90.jpg")]) { _ in
            await sinLaMedida(m)
        }
    }

    private func sinLaMedida(_ m: Modelo) async {
        func foto(_ n: String) -> Foto? { m.fotos.first { $0.nombre == n } }
        guard let a = foto("neg_a.tif"), let b = foto("neg_b.tif"), let d = foto("digital.jpg") else { return exige(false, "T095: no están las copias") }
        m.espacio = .darkroom
        func abre(_ f: Foto) async -> Bool {
            if m.seleccion != f.id { await m.seleccionar(f.id) }
            return await esperar(tope: 10) { m.seleccion == f.id && m.editada != nil && !m.midiendo } != nil
        }
        func negativo() -> [String: Any] {
            let j = (try? JSONSerialization.jsonObject(with: Data((m.revelado?.texto ?? "{}").utf8))) as? [String: Any]
            return ((j?["interpretation"] as? [String: Any])?["negative"] as? [String: Any]) ?? [:]
        }
        func medida() -> NSDictionary? { negativo()["measured"] as? NSDictionary }
        func aNegativo(_ f: Foto) async {
            exige(await abre(f), "T095: \(f.nombre) no se abre")
            if m.revelado == nil { m.pasarARevelado02() }
            if m.revelado?.material != "negative_bw" { m.cambiarMaterial("negative_bw") }
            exige(await esperar(tope: 15) { m.revelado?.material == "negative_bw" && !m.midiendo && medida() != nil } != nil, "T095: \(f.nombre) no se mide")
        }
        await aNegativo(b)
        let suya = medida(), antesB = m.documento
        await aNegativo(a)
        let deA = medida()
        exige(suya != nil && deA != nil && suya != deA, "T095: las dos fotos miden lo mismo y el paso no distinguiría nada")
        guard let c = m.secciones.flatMap(\.controles).first(where: { $0.id == "negative.exposure" }) else { return exige(false, "T095: sin la exposición de la conversión") }
        let doc0 = m.documento
        m.previsualizar(c, enseñado: 1)
        m.confirmar(c, desde: doc0)
        await finDeEvento("T095, exposición de la conversión")

        // La hoja, por el menú: la conversión marcada, la medida no, y el texto que lo cuenta.
        func copiar(_ marcar: () -> Void) async {
            let pedido = elegirEnMenus(["Edición", "Copiar ajustes…"])
            exige(await esperar(tope: 5) { m.eligiendoGrupos && self.ventanaApp?.attachedSheet != nil } != nil && pedido, "T095: la hoja de copiar no se abre")
            marcar()
            await finDeEvento("T095, marcar")
            await capturar("95_copiar_sin_medida")
            _ = pulsar("Copiar", en: ventanaApp?.attachedSheet) { m.copiarGrupos() }
            exige(await esperar(tope: 5) { !m.eligiendoGrupos && self.ventanaApp?.attachedSheet == nil } != nil, "T095: la hoja de copiar no se cierra")
        }
        func pegar() async {
            _ = await esperar(tope: 3) { self.activaEnMenus(["Edición", "Pegar ajustes"]) == true }
            exige(elegirEnMenus(["Edición", "Pegar ajustes"]), "T095: «Pegar ajustes» no se puede elegir")
            await finDeEvento("T095, pegar")
        }
        await copiar { exige(m.gruposElegidos.contains("convertNegative") && !m.gruposElegidos.contains("negativeMeasurement"), "T095: marcados por defecto: \(m.gruposElegidos.sorted())") }
        exige(await abre(b), "T095: no se vuelve a \(b.nombre)")
        await pegar()
        exige(negativo()["exposure"] as? Double == 1 && medida() == suya && m.aviso == nil,
              "T095: pegar la conversión: exposición \(negativo()["exposure"] ?? "-"), conserva su medida \(medida() == suya), aviso «\(m.aviso ?? "-")»")
        await capturar("95_conversion_pegada")
        undo?.undo()
        await finDeEvento("T095, deshacer")
        exige(m.documento == antesB, "T095: un deshacer no deja la foto como estaba")

        // Con la medida marcada, también la medida; y a una foto digital no va ninguna, y dice cuál se pidió.
        exige(await abre(a), "T095: no se vuelve a \(a.nombre)")
        await copiar { m.gruposElegidos = ["negativeMeasurement"] }
        exige(await abre(b), "T095: no se vuelve a \(b.nombre)")
        await pegar()
        exige(negativo()["exposure"] as? Double == 0 && medida() == deA, "T095: pegar sólo la medida: exposición \(negativo()["exposure"] ?? "-"), la de la otra \(medida() == deA)")
        undo?.undo()
        await finDeEvento("T095, deshacer la medida")
        exige(await abre(d), "T095: no se abre \(d.nombre)")
        if m.revelado == nil { m.pasarARevelado02() }
        let antesD = m.documento
        await pegar()
        let dicho = m.aviso ?? "-"
        exige(m.documento == antesD && dicho.contains("La medida del escaneo no se pegó"), "T095: pegar la medida en una foto digital dice «\(dicho)»")
        await cerrarAviso(m)
        paso("conversion_sin_medida_t095", [:])
    }
}
