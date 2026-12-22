import AppKit
import CedarKit
import Foundation

/// T024: un aviso que llega con otro abierto. La app nunca quita un aviso por código (sólo «Vale»), pero sí recibe otro si
/// falla algo con uno a la vista. Medido el 21-dic: no tumbaba la app (60 de 60), pero la hoja seguía enseñando el primero
/// y «Vale» borraba el segundo sin enseñarlo: un error perdido en silencio. Ahora van en cola, uno a la vista cada vez.
extension Guion {
    /// El texto que enseña la hoja del aviso, o `nil` sin hoja.
    func textoHojaAviso() -> String? {
        guard let h = ventanaApp?.attachedSheet else { return nil }
        return controlesDe(h).compactMap { ($0 as? NSTextField)?.stringValue }.first { $0 != "CedarLabs" }
    }

    /// Pulsa «Vale» en la hoja del aviso, como una persona.
    func pulsarVale() -> Bool {
        guard let h = ventanaApp?.attachedSheet,
              let b = controlesDe(h).compactMap({ $0 as? NSButton }).first(where: { $0.title == "Vale" }) else { return false }
        b.performClick(nil)
        return true
    }

    /// La cola: el segundo aviso espera al «Vale» del primero, un repetido no se encola, y se enseñan los dos.
    func colaDeAvisosT024(_ m: Modelo) async {
        m.aviso = "Primer aviso de prueba"
        let primero = await esperar(tope: 3) { self.textoHojaAviso() == "Primer aviso de prueba" } != nil
        exige(primero, "el primer aviso no salió en su hoja: \(textoHojaAviso() ?? "sin hoja")")
        let idPrimero = m.avisoVisible?.id
        m.aviso = "Segundo aviso de prueba"
        m.aviso = "Segundo aviso de prueba"
        m.aviso = "Primer aviso de prueba"
        try? await Task.sleep(for: .milliseconds(300))
        let sigue = textoHojaAviso() == "Primer aviso de prueba"
        exige(sigue, "con otro aviso abierto, la hoja dejó de enseñar el primero: \(textoHojaAviso() ?? "sin hoja")")
        exige(pulsarVale(), "no hay «Vale» en la hoja del primer aviso")
        let segundo = await esperar(tope: 3) { self.textoHojaAviso() == "Segundo aviso de prueba" } != nil
        exige(segundo, "tras «Vale», el segundo aviso no salió: \(textoHojaAviso() ?? "sin hoja"), aviso \(m.aviso ?? "-")")
        // Un cierre atrasado del primero (la hoja avisa dos veces) no puede cerrar el segundo.
        if let idPrimero { m.cerrarAviso(idPrimero) }
        try? await Task.sleep(for: .milliseconds(200))
        let atrasado = textoHojaAviso() == "Segundo aviso de prueba" && m.aviso == "Segundo aviso de prueba"
        exige(atrasado, "un cierre atrasado del primer aviso cerró el segundo: \(textoHojaAviso() ?? "sin hoja")")
        exige(pulsarVale(), "no hay «Vale» en la hoja del segundo aviso")
        let cerrado = await esperar(tope: 3) { self.ventanaApp?.attachedSheet == nil && m.aviso == nil } != nil
        try? await Task.sleep(for: .milliseconds(600))
        let sinMas = ventanaApp?.attachedSheet == nil && m.aviso == nil
        exige(cerrado && sinMas, "tras dos «Vale» queda un aviso (los repetidos se encolaron): \(textoHojaAviso() ?? "-")")
        paso("cola_de_avisos_t024", ["primero_a_la_vista": primero && sigue, "segundo_tras_vale": segundo,
                                     "cierre_atrasado_no_cierra": atrasado,
                                     "sin_repetidos": cerrado && sinMas])
    }

    /// Estrés, sólo con `CEDAR_GUION_SOLO=t024`: 20 vueltas de «aviso A, cambiar de foto en el Darkroom, aviso B encima,
    /// Vale, Vale», con la hoja enseñando cada uno.
    func avisoSobreAvisoT024(_ m: Modelo, p3: Foto, jpg: Foto) async {
        m.espacio = .darkroom
        var vueltas = 0
        for i in 0..<20 {
            m.aviso = "A \(i)"
            guard await esperar(tope: 3, { self.textoHojaAviso() == "A \(i)" }) != nil else {
                exige(false, "vuelta \(i): el aviso A no salió en su hoja (\(textoHojaAviso() ?? "sin hoja"))")
                break
            }
            await m.seleccionar(i % 2 == 0 ? jpg.id : p3.id)
            m.aviso = "B \(i)"
            try? await Task.sleep(for: .milliseconds(200))
            guard pulsarVale(), await esperar(tope: 3, { self.textoHojaAviso() == "B \(i)" }) != nil, pulsarVale(),
                  await esperar(tope: 3, { self.ventanaApp?.attachedSheet == nil && m.aviso == nil }) != nil else {
                exige(false, "vuelta \(i): B no salió tras el «Vale» de A, o no se cerró (\(textoHojaAviso() ?? "sin hoja"))")
                break
            }
            vueltas += 1
        }
        paso("aviso_sobre_aviso_t024", ["vueltas": vueltas])
    }
}
