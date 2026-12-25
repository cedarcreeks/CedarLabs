import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// La herramienta de retocar (0.5, DT085): buscar motas y pelusas en un escaneo de película y quitarlas. Lo que se busca se
/// propone, marcado en la foto, y no cambia nada hasta que se quita; cada clic, cada arrastre y «Quitar las motas» es un paso
/// de deshacer. Buscar y reparar lo hace el motor (`polvo.rs` y `retoque.rs`).
extension Modelo {
    /// Si se puede buscar: en una foto digital sólo se retoca a mano.
    var sePuedeBuscarMotas: Bool { revelado.map { $0.material != "digital" } ?? false }

    func retocarAbiertoOCerrado() {
        trazoRetoque = nil
        motas = []
        retoques = []
        motasBuscadas = false
        buscandoMotas = false
        motasDescartadas = []
        if herramientaRetocar {
            (cuentagotas, ajusteEnFoto, herramientaRecorte) = (nil, nil, false)
            dibujarMascara(nil)
            herramientaLineas = false
            marcasRetoque = true
            retoquesAlDia()
        }
        manosAlDia()
    }

    /// Pone al día lo que se marca en la foto con el documento de ahora: dónde están sus retoques y, si se ha buscado, qué
    /// motas quedan. Una vez cada vez: lo que llega mientras tanto se atiende al acabar.
    func retoquesAlDia() {
        guard tareaMotas == nil else {
            motasPendientes = true
            return
        }
        tareaMotas = Task {
            repeat {
                motasPendientes = false
                guard herramientaRetocar, let r = revelado, let s = revelador?.sesion, let id = seleccion else { break }
                let busca = motasBuscadas && sePuedeBuscarMotas, sensibilidad = sensibilidadMotas
                buscandoMotas = busca
                let res = await Task.detached(priority: .userInitiated) {
                    Result { (try s.retoques(r), busca ? try s.buscarMotas(r, sensibilidad: sensibilidad) : []) }
                }.value
                guard herramientaRetocar, seleccion == id, !motasPendientes else { continue }
                switch res {
                case let .success((puestos, vistas)):
                    if retoques != puestos { retoques = puestos }
                    let quedan = vistas.filter { !motasDescartadas.contains($0.puntos) }
                    if motas != quedan { motas = quedan }
                case let .failure(e): aviso = "No se pudieron buscar las motas: \(e)"
                }
            } while motasPendientes
            buscandoMotas = false
            tareaMotas = nil
        }
    }

    func buscarMotas() {
        guard herramientaRetocar, sePuedeBuscarMotas else { return }
        motasBuscadas = true
        motasDescartadas = []
        marcasRetoque = true
        retoquesAlDia()
    }

    /// Hace un retoque sobre el documento que haya cuando le toque. Si otro cambio se cuela mientras el motor trabaja, se
    /// repite sobre el nuevo.
    private func encolarRetoque(_ nombre: String, _ f: @escaping @Sendable (SesionMotor, DocumentoRevelado) throws -> DocumentoRevelado) {
        let previa = colaRetoque, id = seleccion
        colaRetoque = Task {
            await previa?.value
            while herramientaRetocar, seleccion == id, let r = revelado, let s = revelador?.sesion {
                let anterior = documento
                do {
                    let d = try await Task.detached(priority: .userInitiated) { try f(s, r) }.value
                    guard seleccion == id else { return }
                    if documento == anterior {
                        pasoPropio { confirmar(.proceso2(d), desde: anterior, nombre: nombre) }
                        return
                    }
                } catch {
                    aviso = "No se pudo retocar: \(error)"
                    return
                }
            }
        }
    }

    /// Un paso de deshacer que no llega dentro de un evento, sino cuando el motor acaba. AppKit junta todo lo que se apunta
    /// hasta el evento siguiente: dos clics seguidos, con el ratón quieto, se deshacían de una vez (23-dic).
    func pasoPropio(_ f: () -> Void) {
        guard let u = undoManager, u.groupingLevel == 0 else { return f() }
        u.groupsByEvent = false
        u.beginUndoGrouping()
        f()
        u.endUndoGrouping()
        u.groupsByEvent = true
    }

    /// Quita todas las propuestas, en un paso de deshacer.
    func quitarMotas() {
        let lista = motas
        guard !lista.isEmpty else { return }
        encolarRetoque(lista.count == 1 ? "Quitar una mota" : "Quitar \(lista.count) motas") { try $0.quitarMotas($1, lista) }
    }

    func descartarMotas() {
        motasDescartadas += motas.map(\.puntos)
        motas = []
    }

    func quitarRetoques() {
        encolarRetoque("Borrar los retoques") { try $1.sinRetoque(nil) }
    }

    /// La marca bajo un punto de la vista: una propuesta antes que un retoque, y la más cercana.
    func marcaRetoque(en p: CGPoint, lienzo: CGSize, tolerancia: CGFloat) -> (mota: Mota, propuesta: Bool)? {
        guard marcasRetoque, lienzo.width > 0 else { return nil }
        let aspecto = lienzo.height / lienzo.width, t = Double(tolerancia / lienzo.width)
        let cerca = { (l: [Mota]) -> Mota? in
            l.map { ($0, $0.distancia(x: p.x, y: p.y, aspecto: aspecto)) }.filter { $0.1 <= $0.0.radio_vista + t }.min { $0.1 < $1.1 }?.0
        }
        return cerca(motas).map { ($0, true) } ?? cerca(retoques).map { ($0, false) }
    }

    /// Pulsar en la vista (`p`, de 0 a 1). Con ⌥, sobre una marca: descarta la propuesta o borra el retoque.
    func empezarRetoque(en p: CGPoint, lienzo: CGSize, tolerancia: CGFloat, opcion: Bool) {
        guard herramientaRetocar else { return }
        guard opcion else {
            trazoRetoque = [p]
            return
        }
        guard let (m, propuesta) = marcaRetoque(en: p, lienzo: lienzo, tolerancia: tolerancia) else { return }
        if propuesta {
            motasDescartadas.append(m.puntos)
            motas.removeAll { $0.puntos == m.puntos }
        } else {
            encolarRetoque("Borrar un retoque") { s, d in
                guard let i = try s.retoques(d).firstIndex(where: { $0.puntos == m.puntos }) else { return d }
                return try d.sinRetoque(i)
            }
        }
    }

    func moverRetoque(a p: CGPoint, lienzo: CGSize) {
        guard let u = trazoRetoque?.last, lienzo.width > 0 else { return }
        // un punto cada cuarto de radio basta para el trazo
        guard hypot(p.x - u.x, (p.y - u.y) * lienzo.height / lienzo.width) >= tamanoRetoque / 400 else { return }
        trazoRetoque?.append(p)
    }

    func terminarRetoque(lienzo: CGSize) {
        guard let t = trazoRetoque, let a = t.first else { return }
        trazoRetoque = nil
        let radio = tamanoRetoque / 100, aspecto = lienzo.width > 0 ? lienzo.height / lienzo.width : 1
        // un clic con pulso sigue siendo un clic
        let clic = t.allSatisfy { hypot($0.x - a.x, ($0.y - a.y) * aspecto) < radio / 2 }
        let puntos = clic ? [a] : t
        encolarRetoque("Retocar") { try $0.retocar($1, puntos: puntos, radio: radio) }
    }
}

extension Darkroom {
    /// Con la herramienta de retocar abierta: las marcas y los gestos. Mirando el «antes» o comparando, no se retoca.
    var capaRetoque: LienzoVisor.CapaRetoque? {
        guard m.herramientaRetocar, !m.herramientaRecorte, m.cuentagotas == nil, !m.mostrandoAntes else { return nil }
        let m = self.m
        return LienzoVisor.CapaRetoque(
            dibujo: .init(propuestas: m.marcasRetoque ? m.motas : [], retoques: m.marcasRetoque ? m.retoques : [],
                          trazo: m.trazoRetoque ?? [], radio: m.tamanoRetoque / 100),
            empezar: { m.empezarRetoque(en: $0, lienzo: $1, tolerancia: $2, opcion: $3) },
            mover: { m.moverRetoque(a: $0, lienzo: $1) },
            terminar: { m.terminarRetoque(lienzo: $0) })
    }
}

struct SeccionRetocar: View {
    @Bindable var m: Modelo

    var body: some View {
        Section("Motas y retoques") {
            Toggle("Herramienta de retocar (Q)", isOn: $m.herramientaRetocar)
            if m.herramientaRetocar {
                if m.sePuedeBuscarMotas {
                    HStack {
                        Button("Buscar motas") { m.buscarMotas() }.disabled(m.buscandoMotas)
                            .help("Busca en el escaneo las motas y pelusas que se ven, y las marca. No cambia nada hasta que las quitas.")
                        if m.buscandoMotas { ProgressView().controlSize(.small) }
                    }
                    if m.motasBuscadas {
                        deslizador("Sensibilidad", $m.sensibilidadMotas, 0...100, "\(Int(m.sensibilidadMotas.rounded()))")
                            .help("Más, encuentra motas más tenues y propone más cosas que no lo son.")
                        Text(m.motas.isEmpty ? (m.buscandoMotas ? "Buscando…" : "No se ve ninguna mota")
                            : m.motas.count == 1 ? "1 mota marcada en amarillo" : "\(m.motas.count) motas marcadas en amarillo")
                            .foregroundStyle(.secondary)
                        HStack {
                            Button("Quitar todas") { m.quitarMotas() }
                            Button("Descartar") { m.descartarMotas() }.help("Deja de proponer éstas, sin quitarlas de la foto")
                        }
                        .disabled(m.motas.isEmpty)
                    }
                } else {
                    Text("Las motas se buscan solas en los escaneos de película; en una foto digital se quitan a mano.")
                        .font(.caption).foregroundStyle(.secondary)
                }
                deslizador("Tamaño a mano", $m.tamanoRetoque, 0.1...5,
                           String(format: "%.1f %%", m.tamanoRetoque).replacingOccurrences(of: ".", with: ","))
                Toggle("Ver las marcas", isOn: $m.marcasRetoque)
                Toggle("Ver las motas en blanco (A)", isOn: $m.verMotas)
                    .help("La foto en negro y en blanco lo pequeño que destaca de lo de alrededor: motas, pelusas y arañazos.")
                if m.verMotas {
                    deslizador("Cuánto se ve", $m.sensibilidadVistaMotas, 0...100, "\(Int(m.sensibilidadVistaMotas.rounded()))")
                }
                Text("Clic en una mota: la quita. Arrastrar: quita lo que pintas. ⌥ y clic en una marca: descarta la propuesta o borra el retoque.")
                    .font(.caption).foregroundStyle(.secondary)
                if !m.retoques.isEmpty {
                    Button(m.retoques.count == 1 ? "Borrar el retoque" : "Borrar los \(m.retoques.count) retoques") { m.quitarRetoques() }
                }
            }
        }
    }

    private func deslizador(_ nombre: String, _ valor: Binding<Double>, _ rango: ClosedRange<Double>, _ texto: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(nombre)
                Spacer()
                Text(texto).font(.body.monospacedDigit()).foregroundStyle(.secondary)
            }
            Slider(value: valor, in: rango).labelsHidden().accessibilityLabel(nombre)
        }
    }
}
