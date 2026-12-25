import CedarDesignSystem
import CedarKit
import SwiftUI

/// Darkroom: la foto en grande y, a la derecha, el inspector: el revelado de 0.2 (material e interpretación primero, y
/// después las secciones de Lightcraft en el orden de la tubería, I13.1) o, en una versión de 0.1, sus dos controles; y lo
/// que hay que saber de la foto (histograma, recorte, color). Sólo controles que funcionan (§36.14): la lista la da el motor.
struct Darkroom: View {
    @Bindable var m: Modelo
    /// Cómo está el inspector; lo que se quiere lo dice `m.inspectorQuerido`. Se abre y se cierra con una animación, y al acabar AppKit escribe
    /// aquí cómo quedó: si en medio se le ha pedido lo contrario, escribe lo de antes, y entonces se le vuelve
    /// a pedir (medido el 24-dic, pulsando F a ritmos al azar: al revés 6 de 14 veces sin esto, y ninguna con esto).
    @Estado private var inspector: Bool
    @Estado private var cambioInspector = Date.distantPast

    init(m: Modelo) {
        self.m = m
        _inspector = Estado(initialValue: m.inspectorQuerido)
    }

    var body: some View {
        VStack(spacing: 0) {
            // La misma disposición siempre: con un `if`, cambiar de lado a encima volvería a montar los dos visores.
            (m.fijaEncima ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))) {
                if let f = m.fija { VisorFijo(m: m, fija: f) }
                activa
            }
            if !m.soloSeVe { BarraComparar(m: m) }
        }
        .inspector(isPresented: $inspector) {
            Inspector(m: m).inspectorColumnWidth(min: 260, ideal: 290, max: 360)
        }
        .onChange(of: m.inspectorQuerido) { _, q in
            cambioInspector = Date()
            inspector = q
        }
        .onChange(of: inspector) { _, puesto in
            guard puesto != m.inspectorQuerido else { return }
            if Date().timeIntervalSince(cambioInspector) < 1.5 {
                DispatchQueue.main.async { inspector = m.inspectorQuerido }
            } else if !m.soloSeVe {
                // Lo ha cerrado o abierto quien arrastra su borde.
                m.mostrarInspector = puesto
            }
        }
    }

    private var activa: some View {
        ZStack {
            if m.soloSeVe { Color.black } else { Tema.fondoVisor }
            if let info = m.info, m.hayFoto {
                Visor(editada: m.imagenVisor, original: m.original,
                      pixeles: m.pixelesVisor ?? CGSize(width: info.width, height: info.height),
                      comparar: m.divisionVisible, division: $m.division, apilado: m.apilado, peticionZoom: m.peticionZoom,
                      alCambiarAumento: { m.aumentoCambiado($0) }, alCambiarLienzo: { m.lienzoCambiado($0) },
                      // El «antes» a pantalla completa es otro revelado: el cuentagotas, sólo sobre el de la foto.
                      cuentagotas: m.cuentagotas != nil && !m.verAntes && !m.herramientaRecorte
                          ? { m.elegirConCuentagotas(x: $0, y: $1) } : nil,
                      ladoCuentagotas: m.ladoCuentagotas, guia: m.guiaSobreLaFoto,
                      recorte: capaRecorte, retoque: capaRetoque, mascaras: capaMascaras, lineas: capaLineas, tono: capaTono,
                      alPuntero: { m.punteroCambiado($0) }, acople: m.acople, enNegro: m.soloSeVe)
                    .overlay(alignment: .bottomLeading) { if m.mostrarNavegador, !m.soloSeVe { NavegadorVisor(m: m, mano: m.acople.mano) } }
                    // Con la división, el visor ya pone «Antes» y «Después» a cada lado; a pantalla completa, se dice aquí.
                    .overlay(alignment: .topLeading) {
                        VStack(alignment: .leading, spacing: 0) {
                            if m.verAntes { EtiquetaVisor(texto: m.nombreAntes) } else if let t = m.letreroVista ?? m.letreroCuentagotas ?? m.letreroEnFoto { EtiquetaVisor(texto: t) }
                            if !m.lineasDatos.isEmpty { DatosSobreLaFoto(lineas: m.lineasDatos) }
                        }
                    }
            } else if m.cargando {
                ProgressView().controlSize(.large)
            } else if let f = m.fotoSeleccionada, m.faltan.contains(f.id) {
                FaltaOriginal(m: m, foto: f)
            } else {
                Vacio(m: m)
            }
        }
    }
}

/// El nombre de lo que se ve a pantalla completa cuando no es el revelado («Antes» en 0.2, «Original» en 0.1).
extension Darkroom {
    /// Con la herramienta de recorte abierta (I13.5, G3): lo que el visor dibuja encima del recorte y los gestos.
    var capaRecorte: LienzoVisor.CapaRecorte? {
        guard m.herramientaRecorte, let v = m.vistaRecorte else { return nil }
        let m = self.m
        let guia = Modelo.guias.first { $0.id == m.guiaRecorte && $0.id != "none" }
        return LienzoVisor.CapaRecorte(
            dibujo: .init(vista: v, guia: guia, orientacion: m.orientacionGuia, girando: m.girandoRecorte,
                          enderezando: m.herramientaEnderezar, linea: m.lineaEnderezar, letrero: m.letreroRecorte,
                          asa: m.herramientaEnderezar ? nil : m.asaElegida),
            haciendo: { m.gestoRecorte?.pulsacion },
            empezar: { m.empezarGestoRecorte(en: $0, lienzo: $1, tolerancia: $2, clics: $3, comando: $4) },
            mover: { m.moverGestoRecorte(a: $0, lienzo: $1, mayusculas: $2) },
            terminar: { m.terminarGestoRecorte() })
    }
}

struct EtiquetaVisor: View {
    let texto: String
    var body: some View {
        Text(texto).font(.caption.weight(.semibold)).padding(.horizontal, 8).padding(.vertical, 3)
            .background(.black.opacity(0.55), in: Capsule()).foregroundStyle(.white).padding(10)
            .accessibilityLabel("Se ve: \(texto)")
    }
}

struct Vacio: View {
    var m: Modelo
    var body: some View {
        VStack(spacing: 18) {
            Simbolo(fondo: .oscuro).frame(width: 180)
            Text(m.fotos.isEmpty ? "Importa una foto para empezar" : "Elige una foto de la biblioteca")
                .font(.title3).foregroundStyle(.white.opacity(0.85))
            if m.fotos.isEmpty {
                Button("Importar…") { m.dialogoImportar() }.keyboardShortcut("o").controlSize(.large)
            }
        }
    }
}

// Lo que cambia en cada paso de un arrastre va en su propia vista: dentro del formulario lo rehacía entero (24-dic).
private struct HistogramaDeLaFoto: View {
    let m: Modelo
    var body: some View {
        VistaHistograma(h: m.histograma, original: m.mostrandoAntes ? m.histogramaOriginal : nil, nombreAntes: m.nombreAntes,
                        conGrafica: !m.esRevelado || m.medidor == .histograma)
    }
}

private struct UltimoRevelado: View {
    let m: Modelo
    var body: some View {
        Text(String(format: "Último revelado: %.0f ms (motor %.1f ms)", (m.ultimaLatencia ?? 0) * 1000, (m.ultimoMotor ?? 0) * 1000)
            .replacingOccurrences(of: ".", with: ",") + (m.ultimaVistaPor.map { " · \($0)" } ?? ""))
            .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
    }
}

private struct BotonesDelInspector: View {
    @Bindable var m: Modelo
    var body: some View {
        HStack {
            Button("Restablecer") { m.restablecer() }.disabled(m.restablecido)
            Spacer()
            Toggle("Antes", isOn: $m.verAntes).toggleStyle(.button)
                .help(!m.esRevelado ? "El original tal cual, a pantalla completa (tecla \\)."
                      : "El revelado por defecto con la misma interpretación, a pantalla completa (tecla \\).")
            Toggle("Comparar", isOn: $m.comparar).toggleStyle(.button)
                .help("\(m.nombreAntes) a la izquierda, revelado a la derecha. Arrastra la división (tecla Y).")
        }
    }
}

struct Inspector: View {
    @Bindable var m: Modelo
    @Estado private var antes: Documento?

    var body: some View {
        let _ = (MedidaVistas.cuerposInspector += 1)
        ScrollViewReader { proxy in
        Form {
            let _ = (MedidaVistas.contenidoInspector += 1)
            Section("Histograma") {
                // Los otros tres son del revelado de 0.2 (T086, T095).
                if m.esRevelado {
                    Picker("Medidor", selection: $m.medidor) { ForEach(Medidor.allCases, id: \.self) { Text($0.nombre).tag($0) } }
                        .pickerStyle(.segmented).labelsHidden().help(m.medidor.ayuda)
                    if m.medidor == .lab { DibujoLab(m: m) } else if m.medidor != .histograma { DibujoMedidor(m: m) }
                }
                HistogramaDeLaFoto(m: m)
                if m.esRevelado { LineaLectura(m: m) }
                Toggle("Marcar recorte en la foto (J)", isOn: $m.marcaRecorte)
                    .help("Magenta: recortado en el original. Rojo: luces que recorta el revelado. Azul: sombras.")
            }
            if m.puedeVersionar { VersionesFoto(m: m) }
            // En 0.2 no se mira `edicion`: es leer el documento, y cada paso de un arrastre rehacía el formulario entero.
            if !m.esRevelado, let d = m.edicion {
                Section("Luz (revelado de 0.1)") {
                    deslizador("Exposición", valor: \.exposicion, en: d, rango: DocumentoEdicion.rangoEV, paso: 0.05,
                               formato: { String(format: "%+.2f EV", $0) })
                    deslizador("Contraste", valor: \.contraste, en: d, rango: DocumentoEdicion.rangoContraste, paso: 1,
                               formato: { String(format: "%+.0f", $0) })
                    BotonesDelInspector(m: m)
                }
                Section {
                    Button("Pasar al revelado de 0.2") { m.pasarARevelado02() }
                    Text("Crea una versión nueva con el revelado de 0.2, que empieza por defecto: la exposición y el contraste de 0.1 son otro proceso y no se traducen. Esta versión se queda como está.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            } else if m.esRevelado {
                // El carrete antes que el material: si la foto sigue su interpretación, es el carrete quien la decide (E4).
                if m.procesoDeAntes { AvisoProcesoDeAntes(m: m) }
                if m.carreteDeLaActiva != nil { InterpretacionDelCarrete(m: m) }
                MaterialEInterpretacion(m: m)
                SeccionRecorte(m: m)
                SeccionRetocar(m: m)
                SeccionMascaras(m: m)
                if let presets = Modelo.presets { SeccionPresets(m: m, presets: presets) }
                if !Modelo.recetasCamara.isEmpty { SeccionRecetasCamara(m: m) }
                ForEach(m.secciones.filter { !$0.interpretacion }) { s in SeccionRevelado(m: m, s: s) }
                Section { BotonesDelInspector(m: m) }
            }
            Section("Exportar") {
                Button("Exportar…") { m.abrirHojaExportar() }.disabled(!m.hayFoto || m.lote != nil)
                if let r = m.ultimaExportacion {
                    Label {
                        VStack(alignment: .leading, spacing: 2) {
                            Text((r.path as NSString).lastPathComponent).lineLimit(1)
                            Text("\(r.width) × \(r.height), \(r.bits) bits · original \(r.source_unchanged ? "intacto" : "¡cambiado!")")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    } icon: { Image(systemName: r.source_unchanged ? "checkmark.seal" : "exclamationmark.triangle") }
                }
            }
            if let info = m.info { InfoColor(info: info, integridad: m.integridad, toma: m.toma, esPelicula: m.materialRevelado.map { $0 != "digital" } ?? false, escribir: { m.pedirDatosFoto() }) }
            if m.hayUltimoRevelado { Section { UltimoRevelado(m: m) } }
        }
        .formStyle(.grouped)
        .disabled(!m.hayFoto)
        .background(SeguirElegido(m: m, proxy: proxy))
        }
    }

    /// Deslizador de 0.1 que previsualiza mientras se arrastra y registra un solo paso de deshacer al soltar.
    private func deslizador(_ t: String, valor: WritableKeyPath<DocumentoEdicion, Double>, en d: DocumentoEdicion,
                            rango: ClosedRange<Double>, paso: Double, formato: @escaping (Double) -> String) -> some View {
        let enlace = Binding<Double>(
            get: { m.edicion?[keyPath: valor] ?? 0 },
            set: { guard var e = m.edicion else { return }; e[keyPath: valor] = $0; m.previsualizar(e) })
        return VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(t)
                Spacer()
                Text(formato(d[keyPath: valor]).replacingOccurrences(of: ".", with: ","))
                    .font(.body.monospacedDigit()).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
            .onTapGesture(count: 2) { volverACero(t, valor) }
            Slider(value: enlace, in: rango, step: paso) { editando in
                if editando { antes = m.documento } else if let a = antes {
                    m.confirmar(m.documento, desde: a, nombre: t)
                    antes = nil
                }
            }
            .labelsHidden()
            .accessibilityLabel(t)
        }
        .contextMenu { Button("Volver a 0") { volverACero(t, valor) } }
    }

    private func volverACero(_ t: String, _ valor: WritableKeyPath<DocumentoEdicion, Double>) {
        guard var e = m.edicion else { return }
        e[keyPath: valor] = 0
        m.confirmar(.proceso1(e), desde: m.documento, nombre: t)
    }
}

/// Las versiones de la foto (E5, A7): elegir una, crear una copia de la actual, renombrarla o borrar otra. Lo mismo está en
/// el menú Foto ▸ Versión, que sirve también desde Studio.
struct VersionesFoto: View {
    var m: Modelo
    var body: some View {
        Section("Versión") {
            Picker("Versión", selection: Binding(
                get: { m.versiones.first { $0.current }?.id ?? -1 },
                set: { id in if let v = m.versiones.first(where: { $0.id == id }) { m.elegirVersion(v) } })) {
                ForEach(m.versiones) { Text($0.name).tag($0.id) }
            }
            .labelsHidden()
            VStack(alignment: .leading, spacing: 6) {
                Button("Nueva versión…") { m.pedirNuevaVersion() }
                Button("Renombrar…") { m.pedirRenombrarVersion() }
                Menu("Borrar una versión") {
                    ForEach(m.versiones) { v in Button(v.current ? "\(v.name) (la actual)" : v.name) { m.pedirBorrarVersion(v) } }
                }
                .fixedSize()
            }
            HistorialFoto(m: m)
        }
    }
}

/// «Material e interpretación»: qué es el original (digital, negativo, diapositiva), su medida, su perfil y la conversión
/// del negativo. Va antes del revelado porque es del escaneo, no de cómo se revela (A2).
struct MaterialEInterpretacion: View {
    var m: Modelo
    static let materiales = [
        ("digital", "Digital"), ("negative_bw", "Negativo B/N"), ("negative_colour", "Negativo color (C-41)"),
        ("positive_colour", "Diapositiva (positivo color)"),
    ]
    @Estado private var espacios: [(id: String, nombre: String)] = []

    var body: some View {
        if let r = m.revelado {
            Section("Material e interpretación") {
                Picker("Material", selection: Binding(get: { r.material }, set: { m.cambiarMaterial($0) })) {
                    ForEach(Self.materiales, id: \.0) { Text($0.1).tag($0.0) }
                }
                if r.material != "digital" {
                    HStack {
                        Button(r.material == "positive_colour" ? "Volver a medir el velo" : "Volver a medir el negativo") { m.volverAMedir() }
                            .disabled(m.midiendo)
                        if m.midiendo { ProgressView().controlSize(.small) }
                    }
                    .help(r.material == "positive_colour" ? "Se mide en el margen de la foto: el velo de la montura."
                        : "Se mide dentro del recorte, sin sus bordes: la base de la película y sus tonos más claro y más oscuro. Si cambias el recorte, vuelve a medir.")
                    if r.eleccionesNegativo?.opaco == true {
                        Label("La medida ha cogido algo opaco, como el portanegativos. Recorta la foto a la película y vuelve a medir.",
                              systemImage: "exclamationmark.triangle")
                            .foregroundStyle(.orange).font(.callout)
                    }
                }
                if r.material == "negative_colour" { TecnicoDeLaboratorio(m: m) }
                // El color de un RAW sale de los números del sensor: no hay perfil que cambiar (T067).
                if m.info?.esRaw != true {
                    Picker("Perfil del original", selection: Binding(
                        get: { r.asignado?.rawValue ?? "" },
                        set: { m.asignar($0.isEmpty ? nil : EspacioColor(rawValue: $0)) })) {
                        Text("El del fichero").tag("")
                        ForEach(espacios, id: \.id) { Text("Asignar \($0.nombre)").tag($0.id) }
                    }
                    .help("Asignar un perfil cambia cómo se leen los números del original; no lo convierte (A6).")
                }
                if r.material == "negative_bw" || r.material == "negative_colour" {
                    if r.material == "negative_colour", let l = Modelo.listasColor {
                        Picker("Película", selection: Binding(
                            get: { r.eleccionesNegativo?.preset ?? "" }, set: { m.cambiarEleccionColor("preset", $0) })) {
                            ForEach(l.presets) { Text($0.nombre).tag($0.id) }
                        }
                        .help("El preset de película de Lightcraft: la máscara típica, las curvas y el color de esa película.")
                    }
                    Picker("Conversión", selection: Binding(get: { r.avanzado }, set: { m.cambiarAvanzado($0) })) {
                        Text("Simple").tag(false)
                        Text("Avanzada").tag(true)
                    }
                    .pickerStyle(.segmented)
                    if r.avanzado { ConversionAvanzada(m: m, r: r) }
                }
            }
            .onAppear { if espacios.isEmpty { espacios = (try? EspacioColor.delMotor()) ?? [] } }
            ForEach(m.secciones.filter(\.interpretacion)) { s in SeccionRevelado(m: m, s: s) }
        }
    }
}

/// Lo que sólo tiene la conversión «Avanzada» (I13.2, D7, DT033): el tono (los 13 de Lightcraft) y el cuentagotas de la
/// base de la película, con la base elegida a la vista. En un negativo color (B1), además el aspecto de color, el balance,
/// «Medir» (neutro o con el color de la escena) y el cuentagotas del punto gris; en un B/N no se ven (no mueven un gris).
struct ConversionAvanzada: View {
    var m: Modelo
    let r: DocumentoRevelado

    var body: some View {
        let e = r.eleccionesNegativo
        Picker("Tono", selection: Binding(get: { e?.tono ?? "" }, set: { m.cambiarTono($0) })) {
            ForEach(Modelo.tonos) { Text($0.nombre).tag($0.id) }
        }
        .help("La curva de la conversión: lineal, de cine o de laboratorio, como las da Lightcraft.")
        HStack {
            Toggle(isOn: Binding(get: { m.cuentagotasBase }, set: { m.cuentagotasBase = $0 })) {
                Label("Elegir la base", systemImage: "eyedropper")
            }
            .toggleStyle(.button)
            .help("Pulsa en la foto sobre película sin exponer (el borde o el espacio entre fotogramas): su color será la base.")
            if let b = e?.base, b.count == 3 {
                RoundedRectangle(cornerRadius: 3)
                    .fill(Color(.sRGBLinear, red: b[0], green: b[1], blue: b[2]))
                    .frame(width: 18, height: 18)
                    .overlay(RoundedRectangle(cornerRadius: 3).stroke(.secondary, lineWidth: 0.5))
                    .help("La base elegida; sin ella, la conversión usa la medida.")
                Button("Quitar") { m.quitarBase() }
            }
        }
        if r.material == "negative_colour", let l = Modelo.listasColor { ConversionColor(m: m, r: r, l: l) }
    }
}

/// Lo de «Avanzada» que sólo tiene el negativo color (B1), como en Lightcraft: el aspecto de color, el balance, cómo
/// equilibra la medida el color y el cuentagotas del punto gris.
struct ConversionColor: View {
    var m: Modelo
    let r: DocumentoRevelado
    let l: ListasNegativoColor

    var body: some View {
        let e = r.eleccionesNegativo
        Picker("Aspecto", selection: Binding(get: { e?.aspecto ?? "" }, set: { m.cambiarEleccionColor("look", $0) })) {
            ForEach(l.aspectos) { Text($0.nombre).tag($0.id) }
        }
        .help("Cómo se representan los colores del positivo: neutro, como un escáner de laboratorio, como una copia o limpio.")
        Picker("Balance", selection: Binding(get: { e?.balance ?? "" }, set: { m.cambiarEleccionColor("wb", $0) })) {
            ForEach(l.balances) { Text($0.nombre).tag($0.id) }
        }
        .help("Una corrección fija de temperatura y tinte para películas que una conversión neutra no equilibra.")
        Picker("Medir", selection: Binding(get: { e?.neutro ?? true }, set: { m.cambiarMedida(neutra: $0) })) {
            Text("Neutro").tag(true)
            Text("Color de la escena").tag(false)
        }
        .pickerStyle(.segmented)
        .disabled(m.midiendo)
        .help("Neutro: la media de la escena sale gris. Color de la escena: se conserva (un bosque, un atardecer). Vuelve a medir.")
        HStack {
            Toggle(isOn: Binding(get: { m.cuentagotasGris }, set: { m.cuentagotasGris = $0 })) {
                Label("Elegir el gris", systemImage: "eyedropper.halffull")
            }
            .toggleStyle(.button)
            .help("Pulsa en la foto sobre algo que deba salir gris (una pared, el asfalto): manda sobre el equilibrio de la medida.")
            if let g = e?.gris, g.count == 3 {
                RoundedRectangle(cornerRadius: 3)
                    .fill(Color(.sRGBLinear, red: g[0], green: g[1], blue: g[2]))
                    .frame(width: 18, height: 18)
                    .overlay(RoundedRectangle(cornerRadius: 3).stroke(.secondary, lineWidth: 0.5))
                    .help("El punto gris elegido, en el negativo.")
                Button("Quitar") { m.quitarGris() }
            }
        }
    }
}

/// Una sección del revelado, plegable: sus controles esenciales y, dentro de «Más», el resto.
struct SeccionRevelado: View {
    @Bindable var m: Modelo
    let s: SeccionInspector

    var body: some View {
        let _ = (MedidaVistas.secciones += 1)
        Section {
            DisclosureGroup(isExpanded: Binding(
                get: { m.desplegadas.contains(s.id) },
                set: { if $0 { m.desplegadas.insert(s.id) } else { m.desplegadas.remove(s.id) } })) {
                if let perfiles = s.perfiles { PerfilYTratamiento(m: m, perfiles: perfiles, tratamiento: s.tratamiento ?? false) }
                // los deslizadores de un color cogido ya se apagan solos
                Group { propio }.opacity(m.seccionApagada(s.id) && s.id != Modelo.seccionPuntos ? 0.45 : 1)
                ForEach(s.controles.filter(\.esencial)) { DeslizadorRevelado(m: m, c: $0) }
                let mas = s.controles.filter { !$0.esencial }
                if !mas.isEmpty {
                    DisclosureGroup("Más", isExpanded: Binding(
                        get: { m.masDesplegadas.contains(s.id) },
                        set: { if $0 { m.masDesplegadas.insert(s.id) } else { m.masDesplegadas.remove(s.id) } })) {
                        ForEach(mas) { DeslizadorRevelado(m: m, c: $0) }
                    }
                }
            } label: {
                CabeceraSeccion(m: m, s: s)
            }
        }
    }

    /// Lo que la sección lleva además de sus deslizadores.
    @ViewBuilder private var propio: some View {
        if let modos = s.perspectiva { PerspectivaYRestriccion(m: m, modos: modos) }
        switch s.id {
        case "luz": AutoDeLaLuz(m: m)
        case "color": BalanceDeBlancos(m: m)
        case Modelo.seccionMezcla: MezclaDesdeLaFoto(m: m)
        case Modelo.seccionPuntos: EditorColorPunto(m: m)
        case Modelo.seccionMezclaBn:
            MezclaAutomatica(m: m)
            MezclaDesdeLaFoto(m: m)
        case Modelo.seccionCurva: EditorCurva(m: m)
        default: EmptyView()
        }
    }
}

/// Encima de los deslizadores de «Geometría» (I13.5, G4, DT048), como en Lightcraft: la perspectiva automática (un modo y
/// «Actualizar», que la vuelve a analizar; la nota, si no pudo hacerla entera) y «Restringir al recorte».
struct PerspectivaYRestriccion: View {
    var m: Modelo
    let modos: [ModoPerspectiva]

    var body: some View {
        if let v = m.vistaRecorte {
            HStack {
                Picker("Perspectiva", selection: Binding(get: { v.perspectiva }, set: { id in
                    if id == Modelo.modoGuiado { return m.perspectivaGuiada() }
                    m.herramientaLineas = false
                    m.corregirPerspectiva(id, nombre: modos.first { $0.id == id }?.nombre ?? id)
                })) {
                    ForEach(modos) { Text($0.nombre).tag($0.id) }
                }
                .help("Elegir un modo pone a cero el ángulo del recorte y los deslizadores de girar y de perspectiva")
                if v.perspectiva != Modelo.modoGuiado {
                    Button("Actualizar") {
                        m.corregirPerspectiva(v.perspectiva, nombre: modos.first { $0.id == v.perspectiva }?.nombre ?? v.perspectiva)
                    }
                    .disabled(v.perspectiva == "off" || m.analizandoGeometria)
                    .help("Vuelve a analizar la foto con el mismo modo (tras cambiar la óptica o el recorte)")
                }
            }
            .disabled(m.analizandoGeometria)
            if v.perspectiva == Modelo.modoGuiado {
                HStack {
                    Toggle("Dibujar líneas", isOn: Binding(get: { m.herramientaLineas }, set: { m.herramientaLineas = $0 }))
                        .toggleStyle(.button)
                        .help("Dibujar y mover las líneas sobre la foto (⇧T)")
                    Spacer()
                    Button("Quitarlas") { m.quitarLineas() }.disabled(m.vistaLineas.isEmpty)
                }
                Text(m.queDibujar).font(.caption).foregroundStyle(.secondary)
            }
            if let n = m.notaPerspectivaVisible { Text(n).font(.caption).foregroundStyle(.secondary) }
            Toggle("Restringir al recorte", isOn: Binding(get: { v.restringir }, set: { m.restringirAlRecorte($0) }))
                .help("Lo que deforme la foto encoge el recorte hasta que quepa sin bordes vacíos")
        }
    }
}

/// Los presets de fábrica de Lightcraft (I13.2, D4, DT032): un menú por grupos, y la cantidad del último aplicado
/// (0–200 %) mientras el documento sea el que dejó. La cantidad se compone sobre la foto de antes del preset. Las favoritas
/// (I13.4, X9, DT043), arriba de cada menú y también en su sitio, como en Lightcraft.
struct SeccionPresets: View {
    var m: Modelo
    let presets: Presets
    @Estado private var antes: Documento?

    var body: some View {
        Section("Ajustes preestablecidos") {
            Menu("Aplicar un preset") {
                let favoritos = presets.presets.filter { m.presetsFavoritos.contains($0.id) }
                if !favoritos.isEmpty {
                    Section("Favoritos") { ForEach(favoritos) { p in Button(p.nombre) { m.aplicarPreset(p.id) } } }
                    Divider()
                }
                ForEach(presets.grupos) { g in
                    Menu(g.nombre) { ForEach(presets.de(g.id)) { p in Button(p.nombre) { m.aplicarPreset(p.id) } } }
                }
                MenuPresetsImportados(m: m)
                Divider()
                Menu("Marcar como favorito") {
                    ForEach(presets.grupos) { g in
                        Menu(g.nombre) {
                            ForEach(presets.de(g.id)) { p in
                                Toggle(p.nombre, isOn: Binding(get: { m.presetsFavoritos.contains(p.id) }, set: { _ in m.alternarFavoritoPreset(p.id) }))
                            }
                        }
                    }
                }
            }
            .help("Los presets de fábrica de Lightcraft y los de CedarLabs: Noritsu en Laboratorio, y los estilos Tri-X y Double-X en Blanco y negro. Cambian los deslizadores que nombran; los demás se quedan.")
            Button("Ver muestras de todos…") { m.muestras.seleccion = .todos; m.abrirMuestras() }
                .help("Cada preset y cada receta, sobre fotos de muestra.")
            MenuLightroom(m: m)
            if !m.recetasRevelado.isEmpty {
                Menu(m.tituloAplicarReceta) { MenuRecetas(m: m) }
                    .help("Tus recetas de revelado: pegan los grupos con que se guardaron; lo demás de la foto se queda.")
            }
            if let p = m.presetVigente {
                VStack(alignment: .leading, spacing: 2) {
                    HStack {
                        Text("Cantidad de «\(p.nombre)»")
                        Spacer()
                        Text("\(Int(p.cantidad.rounded())) %").font(.body.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    Slider(value: Binding(get: { m.presetVigente?.cantidad ?? 100 }, set: { m.previsualizarCantidad($0) }),
                           in: 0...200, step: 1) { editando in
                        if editando { antes = m.documento } else if let a = antes {
                            m.confirmarCantidad(desde: a)
                            antes = nil
                        }
                    }
                    .labelsHidden()
                    .accessibilityLabel(p.receta == nil ? "Cantidad del preset" : "Cantidad de la receta")
                }
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(FondoElegido(m: m, id: Modelo.idCantidad))
                .id(Modelo.idCantidad)
                .help((p.receta == nil ? "100 %: el preset tal cual. Menos lo suaviza; más lo acentúa, sin salirse del rango de cada control. "
                                       : "100 %: la receta tal cual. Menos la suaviza; más la acentúa, sin salirse del rango de cada control. ")
                      + Modelo.ayudaFlechas)
            }
        }
    }
}

/// Las recetas de Fujifilm (T050): se elige una, se ve lo que hay que poner en la cámara y se aplica a la foto, que es
/// aplicar su preset de fábrica (con su cantidad y su deshacer). La ficha va aquí y no en una hoja para verla con la foto.
struct SeccionRecetasCamara: View {
    @Bindable var m: Modelo

    var body: some View {
        Section("Recetas de Fujifilm") {
            Menu(m.recetaCamara.map { "Receta: \($0.nombre)" } ?? "Elegir una receta") {
                ForEach(Modelo.recetasCamara) { r in Button(r.nombre) { m.recetaCamara = r } }
                if m.recetaCamara != nil {
                    Divider()
                    Button("Cerrar la ficha") { m.recetaCamara = nil }
                }
            }
            .help("Cada receta se aplica a la foto como un preset y dice qué poner en la cámara para acercarse a ese aspecto.")
            if let suya = m.toma?.receta, suya.id != m.recetaCamara?.id, let r = Modelo.recetasCamara.first(where: { $0.id == suya.id }) {
                Button("La de esta foto: \(suya.nombre)") { m.recetaCamara = r }
                    .help("Los ajustes de la cámara con que se hizo son los de esta ficha.")
            }
            if let r = m.recetaCamara {
                if m.toma?.receta?.id == r.id, m.info?.esRaw == false {
                    Text("Esta foto ya la trae puesta de la cámara: aplicarla aquí la pondría dos veces.")
                        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Text(r.resumen).font(.callout).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button("Aplicar a la foto") { m.aplicarPreset(r.preset) }
                    Button("Ver muestras…") { m.abrirMuestras(receta: r) }
                }
                AjustesReceta(r: r)
                NotasReceta(r: r)
            }
        }
    }
}

/// Lo que hay que poner en la cámara para una receta, menú a menú.
struct AjustesReceta: View {
    let r: RecetaCamara

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text("En la \(r.camara)").font(.headline)
            FilasAjustes(ajustes: r.ajustes)
        }
        .textSelection(.enabled)
    }
}

/// Ajustes de la cámara, uno por fila: su nombre, el del menú y el valor.
struct FilasAjustes: View {
    let ajustes: [RecetaCamara.Ajuste]

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            ForEach(ajustes) { a in
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(a.nombre)
                        Text(a.menu).font(.caption2).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 8)
                    Text(a.valor).font(.body.monospacedDigit()).fontWeight(.medium).multilineTextAlignment(.trailing)
                }
                .accessibilityElement(children: .combine)
            }
        }
        .textSelection(.enabled)
    }
}

/// Lo que hay que saber de una receta: si está probada en la cámara, y sus notas.
struct NotasReceta: View {
    let r: RecetaCamara

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if !r.probada {
                Label("Sin probar en la cámara: los valores son una traducción a ojo del preset.", systemImage: "exclamationmark.triangle")
            }
            ForEach(r.notas, id: \.self) { Text($0) }
        }
        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// Las recetas de revelado de un menú «Aplicar una receta»: las favoritas arriba (también en su sitio), y todas por carpetas y nombre.
struct MenuRecetas: View {
    var m: Modelo

    var body: some View {
        if !m.recetasFavoritas.isEmpty {
            Section("Favoritas") { ForEach(m.recetasFavoritas) { r in Button(r.nombre) { m.aplicarRecetaRevelado(r) } } }
            Divider()
        }
        ForEach(RecetaRevelado.porCarpetas(m.recetasRevelado), id: \.carpeta) { c in
            if let nombre = c.carpeta {
                Section(nombre) { ForEach(c.dentro) { r in Button(r.nombre) { m.aplicarRecetaRevelado(r) } } }
            } else {
                ForEach(c.dentro) { r in Button(r.nombre) { m.aplicarRecetaRevelado(r) } }
            }
        }
    }
}

/// El perfil y el tratamiento (I13.2): un aspecto de Lightcraft debajo de los deslizadores, por grupos, y el interruptor de
/// blanco y negro, que no se ofrece en un negativo B/N y no quita el blanco y negro de un perfil B/N.
struct PerfilYTratamiento: View {
    var m: Modelo
    let perfiles: [PerfilCreativo]
    let tratamiento: Bool

    var body: some View {
        let grupos = perfiles.reduce(into: [String]()) { if !$0.contains($1.grupo) { $0.append($1.grupo) } }
        Picker("Perfil", selection: Binding(get: { m.aspecto?.perfil ?? "" }, set: { m.cambiarPerfil($0) })) {
            ForEach(grupos, id: \.self) { g in
                Section(g) { ForEach(perfiles.filter { $0.grupo == g }) { Text($0.nombre).tag($0.id) } }
            }
        }
        .help("Un aspecto debajo de los deslizadores, que se quedan donde están; no cambia cómo se leen los colores del original.")
        if tratamiento, let a = m.aspecto {
            Toggle("Blanco y negro", isOn: Binding(get: { a.bn }, set: { m.cambiarBlancoYNegro($0) }))
                .disabled(a.bnPorPerfil)
                .help(a.bnPorPerfil
                      ? "Lo pone en blanco y negro el perfil: para volver al color, elige un perfil de color."
                      : "Los grises salen de la mezcla de blanco y negro; lo que sólo mueve el color se apaga.")
        }
    }
}

/// Un control del revelado de 0.2: arrastrar previsualiza sin deshacer; soltar deja un paso de deshacer y guarda; doble
/// clic en el nombre (o el menú) vuelve al valor por defecto. Si sólo actúa con otro, se ve apagado y dice por qué.
struct DeslizadorRevelado: View {
    var m: Modelo
    let c: ControlInspector
    @Estado private var antes: Documento?

    var body: some View {
        let _ = (MedidaVistas.cuerposDeslizador += 1)
        // Sólo su celda (B4): mover otro deslizador no vuelve a evaluar éste.
        let celda = m.celda(c)
        let activo = celda.activo
        let v = celda.valor
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(c.nombre)
                Spacer()
                Text(c.texto(v)).font(.body.monospacedDigit()).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
            .onTapGesture(count: 2) { m.restablecer(c) }
            // Sin `step:`: NSSlider pondría una marca por paso (cientos por control) y las rehace en cada maquetado; con más de
            // cien deslizadores, cambiar de foto paraba el hilo principal segundos (T020). La rejilla del paso, a mano.
            Slider(value: Binding(get: { celda.valor }, set: { m.previsualizar(c, enseñado: c.cuantizar($0)) }),
                   in: c.min...c.max) { editando in
                if editando { antes = m.documento } else if let a = antes {
                    m.confirmar(c, desde: a)
                    antes = nil
                }
            }
            // Sin esto el formulario guarda medio ancho para una etiqueta vacía, y el deslizador se queda en la otra mitad (T046).
            .labelsHidden()
            .accessibilityLabel(c.nombre)
        }
        .opacity(activo ? 1 : 0.45)
        .padding(.horizontal, 6).padding(.vertical, 2)
        .background(FondoElegido(m: m, id: c.id))
        .id(c.id)
        .help(activo ? "\(Modelo.ayudaFlechas) Doble clic en el nombre: valor por defecto.\(Modelo.ayudaVista(c))" : m.motivo(c))
        .contextMenu { Button("Valor por defecto") { m.restablecer(c) } }
    }
}

/// Lo que el motor sabe del color de la foto, dicho claro: si el perfil se asignó, se ve (DT004).
struct InfoColor: View {
    let info: InfoImagen
    let integridad: BibliotecaMotor.Integridad?
    var toma: FichaToma?
    var esPelicula = false
    var escribir: () -> Void = {}
    @Estado private var verAjustes = false
    var body: some View {
        Section("Fichero") {
            LabeledContent("Formato", value: info.esRaw ? "\(info.format), RAW de cámara"
                : "\(info.format), \(info.bits) bits, \(info.channels == 1 ? "gris" : "RGB")")
            LabeledContent("Tamaño", value: "\(info.width) × \(info.height)")
            LabeledContent("Color") {
                Label(info.origenColor, systemImage: info.colorAsignado ? "exclamationmark.circle" : "checkmark.circle")
                    .foregroundStyle(info.colorAsignado ? Tema.cedro : .secondary)
            }
            if !info.esRaw { LabeledContent("Perfil", value: info.profile) }
            if let integridad {
                LabeledContent("Original", value: integridad == .intacto ? "intacto (SHA-256)" : integridad == .modificado ? "¡modificado fuera de CedarLabs!" : "no está")
            }
            ForEach(info.notes, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
            if let filas = toma?.filas, !filas.isEmpty {
                ForEach(filas) { LabeledContent($0.nombre, value: $0.valor) }
                if let a = toma?.ajustes_camara, !a.isEmpty {
                    DisclosureGroup(isExpanded: $verAjustes) { FilasAjustes(ajustes: a) } label: {
                        // También con el nombre: la flecha sola es pequeña.
                        Text("Ajustes de la cámara").frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(Rectangle()).onTapGesture { verAjustes.toggle() }
                    }
                        .help("Lo que se eligió en la cámara para la imagen, con los nombres de sus menús.")
                }
                if esPelicula {
                    Text("Lo que no hayas escrito tú es del fichero, o sea, de la copia: los datos de quien disparó la película no van en él.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            Button("Datos de la foto…", action: escribir)
                .help("Escribir el título, la fecha, la cámara, el autor… (⇧⌘I). Salen en lo que exportes.")
        }
    }
}

/// «Copiar ajustes» en 0.2 (I13.2, D3): los grupos de Lightcraft, en dos columnas; se pegan sólo los marcados.
/// La interpretación del carrete de la foto activa (E4): si la comparte, quién la sigue, y los tres gestos.
struct InterpretacionDelCarrete: View {
    @Bindable var m: Modelo

    var body: some View {
        if let c = m.carreteDeLaActiva {
            Section("Carrete «\(c.name)»") {
                if let material = m.compartidas[c.id] {
                    Text("Comparte la interpretación de \(Modelo.conArticulo(material)). "
                         + (m.activaSigueCarrete ? "Esta foto la sigue." : "Esta foto es una excepción: tiene la suya."))
                    let fotos = m.fotos(deCarrete: c.id)
                    let siguen = fotos.filter { m.siguen[$0.id] == true }, excepciones = fotos.filter { m.siguen[$0.id] != true }
                    Text("La siguen: \(Self.lista(siguen)) · excepciones: \(Self.lista(excepciones))")
                        .font(.caption).foregroundStyle(.secondary)
                    // Uno debajo de otro: en una fila, el ancho del inspector los cortaba («Compart…», visto en la captura).
                    VStack(alignment: .leading, spacing: 6) {
                        Button(m.activaSigueCarrete ? "Hacer una excepción" : "Seguir al carrete") { m.seguirCarrete(!m.activaSigueCarrete) }
                        Button("Compartir la de esta foto") { m.compartirConCarrete() }
                        Button("Dejar de compartir") { m.dejarDeCompartir() }
                    }
                } else {
                    Text("No comparte interpretación: cada foto tiene la suya.")
                    Button("Compartir la de esta foto con el carrete") { m.compartirConCarrete() }
                }
                Text("La interpretación es el material y la conversión del negativo. Compartirla la cambia en las fotos que la "
                     + "siguen; su revelado (luz, color…) no cambia.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    /// «1, 3, 7», con el número de fotograma de cada una («–» sin número), o «ninguna».
    static func lista(_ f: [Foto]) -> String {
        f.isEmpty ? "ninguna" : f.map { $0.number.map(String.init) ?? "–" }.joined(separator: ", ")
    }
}

struct HojaCopiar: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(m.guardandoReceta ? "Guardar los ajustes como receta" : m.sincronizando ? "Sincronizar ajustes" : "Copiar ajustes")
                .font(.headline)
            Text((m.sincronizando ? "De la foto activa a las otras \(m.fotosElegidas.count - 1) elegidas, en un paso de deshacer. "
                  : m.guardandoReceta ? "Los ajustes de la foto activa, con los grupos marcados. Aplicar la receta es pegarlos: "
                  + "sólo cambian esos grupos; lo demás de la foto se queda. " : "")
                 + (m.guardandoReceta ? "" : "Al pegar, sólo cambian los grupos marcados; lo demás de la foto se queda. ")
                 + "La conversión del negativo y la medida del escaneo sólo se pegan entre fotos del mismo material; sin marcar la medida, "
                 + "cada foto se queda con la suya.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if m.guardandoReceta {
                TextField("Nombre de la receta", text: Binding(get: { m.nombreReceta }, set: { m.nombreReceta = $0 }))
                    .accessibilityLabel("Nombre de la receta")
                if let e = m.errorReceta { Text(e).font(.caption).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true) }
            }
            let mitad = (Modelo.grupos.count + 1) / 2
            HStack(alignment: .top, spacing: 24) {
                columna(Modelo.grupos.prefix(mitad))
                columna(Modelo.grupos.dropFirst(mitad))
            }
            HStack {
                Button("Todos") { m.gruposElegidos = Set(Modelo.grupos.map(\.id)) }
                Button("Ninguno") { m.gruposElegidos = [] }
                Button("Por defecto") { m.gruposElegidos = Set(Modelo.grupos.filter(\.porDefecto).map(\.id)) }
                Spacer()
                Button("Cancelar") { m.cerrarHojaGrupos() }.keyboardShortcut(.cancelAction)
                Button(m.guardandoReceta ? "Guardar" : m.sincronizando ? "Sincronizar" : "Copiar") {
                    if m.guardandoReceta { m.guardarRecetaRevelado() } else if m.sincronizando { m.sincronizar() } else { m.copiarGrupos() }
                }
                .keyboardShortcut(.defaultAction)
                .disabled(m.gruposElegidos.isEmpty || (m.guardandoReceta && m.nombreReceta.trimmingCharacters(in: .whitespaces).isEmpty))
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private func columna(_ grupos: ArraySlice<GrupoAjustes>) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(grupos)) { g in
                Toggle(g.nombre, isOn: Binding(
                    get: { m.gruposElegidos.contains(g.id) },
                    set: { if $0 { m.gruposElegidos.insert(g.id) } else { m.gruposElegidos.remove(g.id) } }))
            }
        }
    }
}

/// Las recetas de revelado propias (I13.4, X7, DT041): elegir una, ver sus grupos, renombrarla o borrarla. Borrar quita sólo
/// la receta: las fotos a las que se aplicó no cambian.
struct HojaRecetas: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Recetas de revelado").font(.headline)
            if let h = m.hojaRecetas {
                Picker("Receta", selection: Binding(get: { h.elegida }, set: { m.elegirRecetaRevelado($0) })) {
                    ForEach(m.recetasRevelado) { r in Text(r.nombre).tag(Optional(r.id)) }
                }
                if let r = m.recetasRevelado.first(where: { $0.id == h.elegida }) {
                    Text("Pega: \(m.gruposDeReceta(r)).").font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Text("Nombre").frame(width: 56, alignment: .leading)
                    TextField("Nombre", text: Binding(get: { m.hojaRecetas?.nombre ?? "" }, set: { m.hojaRecetas?.nombre = $0 }))
                        .accessibilityLabel("Nombre de la receta")
                }
                HStack {
                    Text("Carpeta").frame(width: 56, alignment: .leading)
                    TextField("Carpeta", text: Binding(get: { m.hojaRecetas?.carpeta ?? "" }, set: { m.hojaRecetas?.carpeta = $0 }), prompt: Text("Sin carpeta"))
                        .accessibilityLabel("Carpeta de la receta")
                    if !m.carpetasDeRecetas.isEmpty {
                        Menu("Elegir") {
                            ForEach(m.carpetasDeRecetas, id: \.self) { c in Button(c) { m.hojaRecetas?.carpeta = c } }
                            Divider()
                            Button("Sin carpeta") { m.hojaRecetas?.carpeta = "" }
                        }
                        .fixedSize()
                    }
                }
                HStack {
                    Button("Poner al día con esta foto") { m.ponerAlDiaReceta() }.disabled(m.recetaQueSePoneAlDia == nil)
                        .help("Guarda en la receta lo que lleva ahora la foto, en los mismos grupos. Las fotos que ya la llevan no cambian.")
                    if h.anterior != nil { Button("Deshacer") { m.volverALaRecetaDeAntes() } }
                }
                if let d = h.dicho { Text(d).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
                if let e = h.error { Text(e).font(.caption).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true) }
                HStack {
                    Button("Borrar") { m.borrarRecetaRevelado() }.disabled(h.elegida == nil)
                    Spacer()
                    Button("Guardar") { m.guardarHojaReceta() }
                        .disabled(h.elegida == nil || h.nombre.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button("Cerrar") { m.hojaRecetas = nil }.keyboardShortcut(.cancelAction)
                }
            }
        }
        .padding(20)
        .frame(width: 420)
    }
}

/// Recorte y giro (I13.5, G3, DT046): el panel de recorte de Lightcraft. La herramienta (R) enseña la foto entera con el
/// recorte encima; la proporción, su bloqueo (A) y su giro (X); el ángulo; los cuartos de vuelta (⌘[ y ⌘]) y los volteos;
/// la guía de composición (O, y su orientación con ⇧O); y restablecer el recorte.
struct SeccionRecorte: View {
    @Bindable var m: Modelo

    var body: some View {
        Section("Recorte y giro") {
            Toggle("Herramienta de recorte (R)", isOn: $m.herramientaRecorte)
            if let v = m.vistaRecorte {
                Menu("Proporción: \(v.nombreProporcion(Modelo.proporciones, propias: m.proporcionesPropias.todas))") {
                    let grupos = Modelo.proporciones.reduce(into: [String]()) { if !$0.contains($1.grupo) { $0.append($1.grupo) } }
                    ForEach(grupos, id: \.self) { g in
                        Section(g) {
                            ForEach(Modelo.proporciones.filter { $0.grupo == g }) { p in
                                Button(p.nombre) { m.ordenRecorte("crop.aspect", ["aspect": p.id], nombre: "Proporción") }
                            }
                        }
                    }
                    ProporcionesTuyas(m: m)
                }
                Toggle("Bloquear la proporción (A)", isOn: Binding(
                    get: { v.proporcion != nil },
                    set: { _ in m.ordenRecorte("crop.aspect", ["aspect": "toggle"], nombre: "Bloquear la proporción") }))
                Button("Girar la proporción (X)") { m.ordenRecorte("crop.rotateAspect", nombre: "Girar la proporción") }
                    .disabled(v.proporcion == nil)
                Button("Recortar al fotograma") { m.recortarAlFotograma() }
                    .disabled(!m.puedeRecortarAlFotograma)
                    .help("En el escaneo de un negativo de 35 mm con margen, quita la película sin exponer y el portanegativos")
                // Como los demás deslizadores: en una sola línea, el nombre se quedaba sin sitio y se partía en tres (T057).
                VStack(alignment: .leading, spacing: 2) {
                    HStack {
                        Text("Ángulo")
                        Spacer()
                        Text(GiroRecorte.texto(v.angulo))
                            .font(.body.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    Slider(value: Binding(get: { v.angulo }, set: { m.anguloRecorte($0) }), in: -45...45) { arrastrando in
                        if !arrastrando { m.terminarGestoRecorte() }
                    }
                    .labelsHidden()
                    .accessibilityLabel("Ángulo")
                }
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(FondoElegido(m: m, id: Modelo.idAngulo))
                .id(Modelo.idAngulo)
                .help(Modelo.ayudaFlechas)
                HStack {
                    Toggle("Enderezar", isOn: Binding(get: { m.herramientaEnderezar }, set: { m.alternarHerramientaEnderezar($0) }))
                    .toggleStyle(.button)
                    .help("Arrastra a lo largo del horizonte; doble clic, «Auto». Con la herramienta de recorte, también con ⌘.")
                    Button("Auto") { m.autoEnderezar() }
                        .disabled(m.analizandoGeometria)
                        .help("Endereza con las líneas de la foto (hasta 5°)")
                    Spacer()
                    // Aquí y no con los cuatro de girar: allí no cabía y salía «Restabl…».
                    Button("Restablecer") { m.ordenRecorte("crop.reset", nombre: "Restablecer el recorte") }
                        .help("Restablecer el recorte (⌘⌥R)")
                }
                HStack {
                    Button { m.ordenRecorte("photo.rotateLeft", nombre: "Girar a la izquierda") } label: {
                        Image(systemName: "rotate.left")
                    }.help("Girar a la izquierda (⌘[)")
                    Button { m.ordenRecorte("photo.rotateRight", nombre: "Girar a la derecha") } label: {
                        Image(systemName: "rotate.right")
                    }.help("Girar a la derecha (⌘])")
                    Button { m.ordenRecorte("photo.flipHorizontal", nombre: "Voltear en horizontal") } label: {
                        Image(systemName: "arrow.left.and.right.righttriangle.left.righttriangle.right")
                    }.help("Voltear en horizontal")
                    Button { m.ordenRecorte("photo.flipVertical", nombre: "Voltear en vertical") } label: {
                        Image(systemName: "arrow.up.and.down.righttriangle.up.righttriangle.down")
                    }.help("Voltear en vertical")
                }
                if m.herramientaRecorte {
                    Picker("Guía (O)", selection: $m.guiaRecorte) {
                        ForEach(Modelo.guias) { g in Text(g.nombre).tag(g.id) }
                    }
                    Button("Orientación de la guía (⇧O)") { m.siguienteOrientacionGuia() }
                    Text("Para afinar, las flechas mueven un paso el asa elegida (⇧, diez): la última que has arrastrado, o con Tab. Esc la suelta.")
                        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    Button("Hecho (Intro)") { m.recorteHecho() }
                }
                if let a = m.avisoRecorte { Text(a).font(.caption).foregroundStyle(.secondary) }
            }
        }
    }
}

/// La foto se reveló con el proceso anterior (T094): se queda como está, y aquí se dice y se ofrece pasarla al nuevo.
private struct AvisoProcesoDeAntes: View {
    let m: Modelo

    var body: some View {
        Section {
            Button("Actualizar al revelado nuevo") { m.actualizarProceso() }
            Text("Esta foto se reveló con una versión anterior y se queda como estaba. Con el nuevo, subir la exposición no quema tanto, y las luces, el mezclador y la gradación se mueven de otra forma: la foto puede cambiar. Se puede deshacer.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }
}
