import AppKit
import CedarKit
import SwiftUI

/// Lo que se ve en vez de la foto (T088): lo que se quema o se pierde al mover un deslizador con ⌥, y las motas en negativo. Lo pinta
/// el motor (`Session::render_control`, `render_motas`); aquí, cuándo.
extension Modelo {
    /// Empieza o acaba de moverse un control: si tiene una vista propia, se mira ⌥ mientras dure. AppKit sigue el arrastre de un
    /// deslizador en su propio bucle y no avisa de las teclas que se pulsan a mitad, así que se pregunta cada poco.
    func vistaDeControlAlDia(_ id: String?) {
        guard let id, conVistaPropia.contains(id) else {
            relojOpcion?.invalidate()
            relojOpcion = nil
            if controlMirado != nil { controlMirado = nil }
            return
        }
        mirarOpcion(id)
        guard relojOpcion == nil else { return }
        let reloj = Timer(timeInterval: 1.0 / 30, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, let a = self.controlQueSeMueve else { return }
                if self.mirarOpcion(a) { self.pedirRevelado() }
            }
        }
        RunLoop.main.add(reloj, forMode: .common)
        relojOpcion = reloj
    }

    /// Pone al día qué se mira; `true` si ha cambiado.
    @discardableResult
    private func mirarOpcion(_ id: String) -> Bool {
        let quiere = opcionPulsada() && revelado != nil && !herramientaRecorte && !mostrandoAntes ? id : nil
        guard quiere != controlMirado else { return false }
        controlMirado = quiere
        return true
    }

    private var conVistaPropia: Set<String> { Set(secciones.flatMap(\.controles).filter { $0.vista == true }.map(\.id)) }

    /// Lo que se está viendo, dicho encima de la foto.
    var letreroVista: String? {
        if let c = controlMirado { return Self.queSeMira(c) }
        return motasEnNegativo ? "Motas en blanco" : nil
    }

    static func queSeMira(_ id: String) -> String {
        switch id {
        case "light.exposure", "light.highlights", "light.whites": "Lo que se quema"
        case "light.shadows", "light.blacks": "Lo que se pierde en negro"
        case "detail.sharpenMasking": "Dónde enfoca, en blanco"
        case "detail.sharpenRadius", "detail.sharpenDetail": "El detalle que se enfoca"
        default: "En gris"
        }
    }

    /// Lo que añade la ayuda de un deslizador que tiene una.
    static func ayudaVista(_ c: ControlInspector) -> String {
        c.vista == true ? " Con ⌥ al arrastrarlo: \(queSeMira(c.id).prefix(1).lowercased() + queSeMira(c.id).dropFirst())." : ""
    }

    // MARK: Las motas

    /// Si se ven las motas en vez de la foto: con la herramienta de retocar abierta.
    var motasEnNegativo: Bool { verMotas && herramientaRetocar && esRevelado && !mostrandoAntes }

    func alternarMotas() { verMotas.toggle() }

    /// La A con la herramienta de retocar abierta. Se atiende aquí, como las letras del recorte, porque la opción del menú puede estar
    /// aún como antes de abrirla.
    func teclaMotas(_ e: NSEvent) -> Bool {
        guard herramientaRetocar, !hojaDelante, e.window?.attachedSheet == nil, !e.isARepeat, e.charactersIgnoringModifiers?.lowercased() == "a",
              e.modifierFlags.isDisjoint(with: [.command, .option, .control, .shift]) else { return false }
        if let campo = e.window?.firstResponder as? NSTextView, campo.isEditable { return false }
        alternarMotas()
        return true
    }
}

/// La foto que hay que dejar a la vista en la rejilla; `n` cuenta las peticiones, que pueden repetir foto.
struct PeticionRejilla: Equatable {
    let id: Foto.ID
    let n: Int
}

/// Por qué la busca la rejilla: los carretes también tienen números, y con el suelto se iría al carrete que lo tuviera.
struct AnclaFoto: Hashable { let id: Foto.ID }
extension Foto { var ancla: AnclaFoto { AnclaFoto(id: id) } }

/// Moverse y ver (T088): el zoom por escalones, la rejilla de Studio, el Finder, los datos sobre la foto, el antes y el después uno
/// encima del otro, y sólo la foto.
extension Modelo {
    /// Una tecla suelta (o con los modificadores que se digan) en la ventana de la app, sin hoja delante ni un campo en el que se escriba.
    func atiende(_ e: NSEvent, _ mods: NSEvent.ModifierFlags = []) -> Bool {
        guard !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil,
              e.modifierFlags.intersection([.command, .option, .control, .shift]) == mods else { return false }
        return (w.firstResponder as? NSTextView)?.isEditable != true
    }

    // MARK: Acercar y alejar

    var puedeAcercar: Bool {
        switch espacio {
        case .darkroom: hayFoto && !hojaDelante
        case .studio: !fotos.isEmpty && elegidasALaVista.isEmpty && !hojaDelante
        case .fujilink: false
        }
    }

    /// ⌘+ y ⌘−: la foto en Darkroom, las miniaturas en Studio.
    func escalon(acercando: Bool) {
        guard puedeAcercar else { return }
        if espacio == .studio {
            tamanoMiniaturas = Cuadricula.tamano(desde: tamanoMiniaturas, mayor: acercando)
            if let id = seleccion { pedirEnLaRejilla(id) }
        } else {
            zoom(acercando ? .acercar : .alejar)
        }
    }

    /// Por la tecla y no sólo por el menú: en un teclado de EE. UU. el «+» va con ⇧, y ⌘= tiene que valer.
    func teclaZoom(_ e: NSEvent) -> Bool {
        guard puedeAcercar, atiende(e, .command) || atiende(e, [.command, .shift]) else { return false }
        switch (e.charactersIgnoringModifiers ?? "", e.modifierFlags.contains(.shift)) {
        case ("+", _), ("=", false): escalon(acercando: true)
        case ("-", false): escalon(acercando: false)
        default: return false
        }
        return true
    }

    // MARK: La rejilla de Studio

    static let claveTamano = CommandLine.arguments.contains("--guion") ? "guion.tamanoMiniaturas" : "tamanoMiniaturas"
    static func tamanoGuardado() -> Double {
        let v = UserDefaults.standard.double(forKey: claveTamano)
        return Cuadricula.tamanos.contains(v) ? v : Cuadricula.tamanoInicial
    }
    static let huecoRejilla = 14.0

    var columnasRejilla: Int { Cuadricula.columnas(ancho: Double(anchoRejilla), minimo: tamanoMiniaturas, hueco: Self.huecoRejilla) }
    /// Las fotos que se ven, por carretes, como están puestas.
    var gruposRejilla: [[Foto.ID]] { (carretes.map { Optional($0.id) } + [nil]).map { visibles(deCarrete: $0).map(\.id) } }

    /// ↑ y ↓: la foto de encima o la de debajo. Mantenida, sigue.
    func teclaRejilla(_ e: NSEvent) -> Bool {
        guard espacio == .studio, elegidasALaVista.isEmpty, [125, 126].contains(e.keyCode), !fotos.isEmpty, atiende(e) else { return false }
        moverFila(abajo: e.keyCode == 125)
        return true
    }

    func moverFila(abajo: Bool) {
        let grupos = gruposRejilla
        guard let a = activaPedida, grupos.contains(where: { $0.contains(a) }) else {
            if let id = abajo ? grupos.first(where: { !$0.isEmpty })?.first : nil { irEnLaRejilla(id) }
            return
        }
        if let id = Cuadricula.vecina(de: a, abajo: abajo, grupos: grupos, columnas: columnasRejilla) { irEnLaRejilla(id) }
    }

    func irEnLaRejilla(_ id: Foto.ID) {
        abrirDespues(id)
        if espacio == .studio { pedirEnLaRejilla(id) }
    }
    private func pedirEnLaRejilla(_ id: Foto.ID) { verEnRejilla = PeticionRejilla(id: id, n: (verEnRejilla?.n ?? 0) + 1) }

    // MARK: El Finder

    /// Los originales de las fotos a las que se refiere el menú y que están en su sitio.
    var originalesALaVista: [URL] { fotosAMarcar.filter { !faltan.contains($0.id) }.map { URL(fileURLWithPath: $0.path) } }
    func enseñarEnElFinder() {
        // Mirado otra vez: puede haberse ido desde la última.
        let hay = originalesALaVista.filter { FileManager.default.fileExists(atPath: $0.path) }
        if hay.isEmpty { aviso = "El original ya no está donde estaba." } else { abrirFinder(hay) }
    }

    // MARK: Los datos sobre la foto

    func siguientesDatos() { datosEnFoto = (datosEnFoto + 1) % 3 }
    var tituloDatos: String { ["Escribir el fichero sobre la foto", "Escribir la toma sobre la foto", "Quitar los datos de la foto"][datosEnFoto] }
    var lineasDatos: [String] {
        guard datosEnFoto > 0, let f = fotoSeleccionada, info != nil else { return [] }
        return FichaToma.sobreLaFoto(datosEnFoto, nombre: f.nombre, tamano: pixelesVisor ?? info.map { CGSize(width: $0.width, height: $0.height) }, toma: toma)
    }

    // MARK: El antes y el después

    /// Y, a los lados; ⌥Y, uno encima del otro. La del modo que ya se ve lo quita; la otra lo cambia.
    func alternarComparar(apilado otro: Bool) {
        if comparar, apilado == otro { comparar = false } else {
            apilado = otro
            if !comparar { comparar = true }
        }
    }

    // MARK: Sólo la foto

    /// Con una herramienta abierta vuelven los paneles, que es donde están sus mandos; al cerrarla se van otra vez.
    var soloSeVe: Bool { soloFoto && espacio == .darkroom && !herramientaRecorte && !herramientaRetocar && !herramientaLineas }

    /// Si el inspector tiene que estar a la vista; ponerlo es cosa de `Darkroom`.
    var inspectorQuerido: Bool { mostrarInspector && !soloSeVe }

    var tituloVentana: String { soloSeVe ? "" : fotoSeleccionada?.nombre ?? "CedarLabs" }
    var subtituloVentana: String { soloSeVe ? "" : fotoSeleccionada?.marcas.frase ?? "" }

    func alternarSoloFoto() {
        if soloFoto {
            soloFoto = false
            if let e = espacioAntesDeSolo, espacio == .darkroom { espacio = e }
            espacioAntesDeSolo = nil
            manosAlDia()
            return
        }
        guard hayFoto, espacio != .fujilink, elegidasALaVista.isEmpty else { return }
        (herramientaRecorte, herramientaRetocar, herramientaLineas) = (false, false, false)
        elegirControl(nil)
        espacioAntesDeSolo = espacio == .darkroom ? nil : espacio
        espacio = .darkroom
        soloFoto = true
        manosAlDia()
    }

    /// F entra y sale; Esc sale.
    func teclaSolo(_ e: NSEvent) -> Bool {
        guard atiende(e), !e.isARepeat else { return false }
        if e.keyCode == 53, soloSeVe { alternarSoloFoto(); return true }
        guard e.charactersIgnoringModifiers?.lowercased() == "f", soloFoto || (hayFoto && espacio != .fujilink && elegidasALaVista.isEmpty) else { return false }
        alternarSoloFoto()
        return true
    }
}

/// La guía de composición sin recortar (T095): la misma de la herramienta de recorte, sobre lo que se ve.
extension Modelo {
    /// La que está puesta sobre la foto; «none», ninguna.
    var guiaElegida: String { guiaEnLaFoto ? guiaRecorte : "none" }

    func elegirGuia(_ id: String) {
        guiaEnLaFoto = id != "none"
        if id != "none" { guiaRecorte = id }
    }

    /// Recortando la lleva el recorte, y con el antes y el después partiría las dos.
    var guiaSobreLaFoto: LienzoVisor.Guia? {
        guard guiaEnLaFoto, !herramientaRecorte, !divisionVisible, let g = Modelo.guias.first(where: { $0.id == guiaRecorte && $0.id != "none" }) else { return nil }
        return .init(guia: g, orientacion: orientacionGuia)
    }
}

/// Las opciones de «Vista» de T088.
struct MenuVer: View {
    var m: Modelo
    var body: some View {
        Button(m.espacio == .studio ? "Miniaturas más grandes" : "Acercar") { m.escalon(acercando: true) }
            .keyboardShortcut("+").disabled(!m.puedeAcercar)
        Button(m.espacio == .studio ? "Miniaturas más pequeñas" : "Alejar") { m.escalon(acercando: false) }
            .keyboardShortcut("-").disabled(!m.puedeAcercar)
        Button(m.soloFoto ? "Volver a los paneles" : "Sólo la foto") { m.atajoDelVisor { m.alternarSoloFoto() } }
            .keyboardShortcut("f", modifiers: []).disabled(!m.hayFoto || m.espacio == .fujilink || m.hojaDelante)
        Toggle("Navegador", isOn: Binding { m.mostrarNavegador } set: { m.mostrarNavegador = $0 })
            .disabled(!m.hayFoto || m.espacio != .darkroom)
        Picker("Guía sobre la foto", selection: Binding { m.guiaElegida } set: { m.elegirGuia($0) }) {
            ForEach(Modelo.guias) { Text($0.nombre).tag($0.id) }
        }
        .disabled(!m.hayFoto || m.espacio != .darkroom)
        Button(m.tituloDatos) { m.siguientesDatos() }.keyboardShortcut("i").disabled(!m.hayFoto || m.espacio != .darkroom)
    }
}

/// Lo que se escribe sobre la foto. No es de la foto: no sale al exportarla ni coge los clics.
struct DatosSobreLaFoto: View {
    let lineas: [String]
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(lineas.enumerated()), id: \.offset) { i, t in Text(t).font(i == 0 ? .headline : .callout) }
        }
        .padding(.horizontal, 10).padding(.vertical, 7)
        .background(.black.opacity(0.55), in: RoundedRectangle(cornerRadius: 8)).foregroundStyle(.white).padding(10)
        .allowsHitTesting(false)
        .accessibilityElement(children: .combine)
    }
}
