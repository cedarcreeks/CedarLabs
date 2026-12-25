import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Elegir las fotos (T078, DT110): buenas, descartadas y estrellas, y ver sólo unas. Las reglas (qué se ve, a dónde se va) están
/// en `Eleccion`, de CedarKit; aquí, la biblioteca, el deshacer y las teclas.
extension Modelo {
    /// La activa, o la que se está abriendo: con dos teclas seguidas, la segunda llega antes de que se abra la primera.
    var activaPedida: Foto.ID? { porAbrir ?? seleccion }

    /// Las que se ven, en el orden de Studio.
    var ordenVisible: [Foto] { filtro.activo ? ordenStudio.filter(filtro.pasa) : ordenStudio }

    func visibles(deCarrete c: Int64?) -> [Foto] { filtro.activo ? fotos(deCarrete: c).filter(filtro.pasa) : fotos(deCarrete: c) }

    /// «12 de 130»: cuántas se ven con el filtro.
    var recuentoVisible: String { "\(fotos.count(where: filtro.pasa)) de \(fotos.count)" }

    /// A las que marca una tecla: en Studio, todas las elegidas, o la activa si se están viendo en grande; en Darkroom, la que se ve.
    var fotosAMarcar: [Foto] {
        switch espacio {
        case .studio where elegidasALaVista.isEmpty: fotosElegidas
        case .studio, .darkroom: fotos.first { $0.id == activaPedida }.map { [$0] } ?? []
        case .fujilink: []
        }
    }

    /// El menú dice a cuántas.
    var tituloMarcar: String { fotosAMarcar.count > 1 ? "Marcar las \(fotosAMarcar.count) elegidas" : "Marcar" }

    /// Pone la marca o las estrellas, en un paso de deshacer; con `avanzar`, pasa a la siguiente que se vea.
    func marcar(_ orden: OrdenMarca, avanzar: Bool = false) {
        let suyas = fotosAMarcar
        guard !suyas.isEmpty else { return }
        let cambian = suyas.filter { orden.aplicada(a: $0.marcas) != $0.marcas }
        if !cambian.isEmpty {
            let antes = cambian.map { ($0.id, $0.marcas) }, despues = cambian.map { ($0.id, orden.aplicada(a: $0.marcas)) }
            guard ponerMarcas(despues) else { return }
            registrarMarcas(volver: antes, repetir: despues, nombre: orden.nombre)
        }
        quedar(marcadas: suyas.map(\.id), avanzar: avanzar)
    }

    /// Las guarda en la biblioteca, todas o ninguna, y pone al día lo que se ve. Si no puede, lo dice y no cambia nada.
    private func ponerMarcas(_ marcas: [(Foto.ID, MarcasFoto)]) -> Bool {
        guard let b = biblioteca else { return false }
        do {
            let nuevas = Dictionary(uniqueKeysWithValues: try b.marcar(marcas.map { (foto: $0.0, marcas: $0.1) }).map { ($0.id, $0) })
            fotos = fotos.map { nuevas[$0.id] ?? $0 }
            return true
        } catch {
            aviso = "No se pudieron guardar las marcas: \(error)"
            return false
        }
    }

    /// Con el destino de la biblioteca y no el del modelo, cuyos pasos se vacían al cambiar de foto (DT008): al elegir se cambia sin parar.
    private func registrarMarcas(volver: [(Foto.ID, MarcasFoto)], repetir: [(Foto.ID, MarcasFoto)], nombre: String) {
        undoManager?.registerUndo(withTarget: deshacerBiblioteca) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.ponerMarcas(volver) else { return }
                self.registrarMarcas(volver: repetir, repetir: volver, nombre: nombre)
                self.quedar()
            }
        }
        undoManager?.setActionName(nombre)
    }

    func ponerFiltro(_ f: FiltroFotos) {
        filtro = f
        quedar()
    }

    func quitarFiltro() { ponerFiltro(FiltroFotos()) }

    /// Entran fotos (un fichero, la cámara, el escáner): si el filtro ocultaría alguna, se quita. Nada llega sin verse.
    func entran(_ nuevas: [Foto]) {
        if !nuevas.allSatisfy(filtro.pasa) { quitarFiltro() }
    }

    /// La activa y las elegidas, después de cambiar las marcas o el filtro.
    private func quedar(marcadas: [Foto.ID] = [], avanzar: Bool = false) {
        let e = Eleccion(activa: activaPedida, elegidas: elegidas).alCambiar(marcadas: marcadas, avanzar: avanzar, orden: ordenStudio, filtro: filtro)
        if elegidas != e.elegidas { elegidas = e.elegidas }
        if let a = e.activa, a != activaPedida { abrirDespues(a) }
    }

    /// Abre una foto desde una tecla. Si llegan más antes de que se abra, sólo se abre la última.
    func abrirDespues(_ id: Foto.ID) {
        porAbrir = id
        Task { if porAbrir == id { await seleccionar(id) } }
    }

    /// Una tecla de elegir, en la ventana de la app; devuelve si era suya. No lo es con una hoja delante ni mientras se escribe en
    /// un campo (un 3 en un deslizador no puntúa la foto); con la herramienta de recorte, X es de la proporción. Mantenida, marca
    /// una vez.
    func teclaElegir(_ e: NSEvent) -> Bool {
        guard espacio != .fujilink, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        let mods = e.modifierFlags.intersection([.command, .option, .control, .shift])
        guard mods.isDisjoint(with: [.command, .option, .control]),
              let orden = OrdenMarca.de(letra: e.characters(byApplyingModifiers: []) ?? "", codigo: e.keyCode),
              !(herramientaRecorte && orden == .marca(.descartada)), !fotosAMarcar.isEmpty else { return false }
        if !e.isARepeat { marcar(orden, avanzar: mods.contains(.shift)) }
        return true
    }
}

/// La ventana de la app, para que las teclas de elegir no valgan en la del escáner ni en la de muestras.
struct VentanaDeLaApp: NSViewRepresentable {
    let m: Modelo
    /// Sólo la foto (T088): la franja del título, que es de la ventana y no de la vista, negra y sin letra.
    var enNegro = false

    final class Vista: NSView {
        weak var modelo: Modelo?
        private var deAntes: (fondo: NSColor, transparente: Bool, barra: Bool)?
        func franja(enNegro: Bool) {
            guard let w = window, enNegro != (deAntes != nil) else { return }
            if enNegro {
                deAntes = (w.backgroundColor, w.titlebarAppearsTransparent, w.toolbar?.isVisible ?? true)
                (w.backgroundColor, w.titlebarAppearsTransparent) = (.black, true)
                w.toolbar?.isVisible = false
            } else if let a = deAntes {
                (w.backgroundColor, w.titlebarAppearsTransparent) = (a.fondo, a.transparente)
                w.toolbar?.isVisible = a.barra
                deAntes = nil
            }
        }
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let window { modelo?.ventana = window }
        }
    }

    func makeNSView(context: Context) -> Vista {
        let v = Vista()
        v.modelo = m
        return v
    }

    func updateNSView(_ v: Vista, context: Context) { v.franja(enNegro: enNegro) }
}

extension Marca {
    var simbolo: String {
        switch self {
        case .buena: "flag.fill"
        case .ninguna: "circle.dashed"
        case .descartada: "xmark.circle.fill"
        }
    }

    /// En el filtro, en plural.
    var plural: String {
        switch self {
        case .buena: "Buenas"
        case .ninguna: "Sin marca"
        case .descartada: "Descartadas"
        }
    }
}

/// «Foto ▸ Marcar» y «Foto ▸ Ver sólo». Las teclas se dicen en el nombre y no como atajos del menú: un atajo sin ⌘ se
/// llevaría el 3 que se teclea en un campo.
struct MenuElegir: View {
    var m: Modelo

    var body: some View {
        Menu(m.tituloMarcar) {
            ForEach([(Marca.buena, "Z"), (.descartada, "X"), (.ninguna, "U")], id: \.0) { x, tecla in
                Toggle("\(x.nombre) (\(tecla))", isOn: Binding(get: { m.fotosAMarcar.allSatisfy { $0.flag == x } }, set: { _ in m.marcar(.marca(x)) }))
            }
            Divider()
            ForEach(0..<6) { n in
                Toggle("\(n == 0 ? "Sin estrellas" : String(repeating: "★", count: n)) (\(n))",
                       isOn: Binding(get: { m.fotosAMarcar.allSatisfy { $0.rating == n } }, set: { _ in m.marcar(.estrellas(n)) }))
            }
            Divider()
            Text("Con ⇧, además se pasa a la siguiente")
        }
        .disabled(m.fotosAMarcar.isEmpty || m.hojaDelante)
        Menu("Ver sólo") {
            ForEach(Marca.allCases, id: \.self) { x in Toggle(x.plural, isOn: m.enFiltro(x)) }
            Divider()
            ForEach(1..<6) { n in
                Toggle(String(repeating: "★", count: n) + (n < 5 ? " o más" : ""),
                       isOn: Binding(get: { m.filtro.estrellas == n }, set: { m.ponerFiltro(FiltroFotos(marcas: m.filtro.marcas, estrellas: $0 ? n : 0)) }))
            }
            Divider()
            Button("Todas") { m.quitarFiltro() }.disabled(!m.filtro.activo)
        }
        .disabled(m.fotos.isEmpty || m.hojaDelante)
    }
}

extension Modelo {
    /// Si el filtro pide esa marca; cambiarlo la pone o la quita.
    func enFiltro(_ x: Marca) -> Binding<Bool> {
        Binding(get: { self.filtro.marcas.contains(x) },
                set: { self.ponerFiltro(FiltroFotos(marcas: $0 ? self.filtro.marcas.union([x]) : self.filtro.marcas.subtracting([x]), estrellas: self.filtro.estrellas)) })
    }
}

/// El filtro, en Studio.
struct BarraFiltro: View {
    var m: Modelo

    var body: some View {
        HStack(spacing: 12) {
            Text("Ver sólo").foregroundStyle(.secondary)
            ForEach(Marca.allCases, id: \.self) { x in
                Toggle(isOn: m.enFiltro(x)) { Label(x.plural, systemImage: x.simbolo) }.toggleStyle(.button)
            }
            HStack(spacing: 2) {
                ForEach(1..<6) { n in
                    Button { m.ponerFiltro(FiltroFotos(marcas: m.filtro.marcas, estrellas: m.filtro.estrellas == n ? 0 : n)) } label: {
                        Image(systemName: n <= m.filtro.estrellas ? "star.fill" : "star")
                            .foregroundStyle(n <= m.filtro.estrellas ? Tema.cedro : .secondary)
                    }
                    .buttonStyle(.plain)
                    .help(n == 5 ? "Con 5 estrellas" : "Con \(n) estrella\(n == 1 ? "" : "s") o más")
                    .accessibilityLabel(n == 5 ? "5 estrellas" : "\(n) estrella\(n == 1 ? "" : "s") o más")
                }
            }
            if m.filtro.activo { LetreroFiltro(m: m) }
            Spacer()
        }
        .help("Marca con Z (buena), X (descartada), U (sin marca) y de 0 a 5 las estrellas; con ⇧, además pasa a la siguiente.")
    }
}

/// «12 de 130» y el botón que lo quita: está donde se ven fotos y sólo con el filtro puesto.
struct LetreroFiltro: View {
    var m: Modelo

    var body: some View {
        HStack(spacing: 6) {
            Text(m.recuentoVisible).monospacedDigit().fontWeight(.medium)
            Button("Ver todas") { m.quitarFiltro() }.controlSize(.small)
        }
        .help("Se ven sólo: \(m.filtro.frase)")
        .fixedSize()
    }
}

/// La marca y las estrellas, encima de una miniatura.
struct InsigniaMarcas: View {
    let marcas: MarcasFoto

    var body: some View {
        if marcas != MarcasFoto() {
            HStack(spacing: 3) {
                if marcas.marca != .ninguna { Image(systemName: marcas.marca.simbolo) }
                if marcas.estrellas > 0 { Text("\(marcas.estrellas)★").monospacedDigit() }
            }
            .font(.caption2.weight(.semibold)).foregroundStyle(.white)
            .padding(.horizontal, 5).padding(.vertical, 2)
            .background(.black.opacity(0.6), in: Capsule())
            .padding(5)
            .accessibilityHidden(true)
        }
    }
}
