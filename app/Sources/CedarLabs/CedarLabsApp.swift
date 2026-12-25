import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI
import CedarScanUI

@main
struct CedarLabsApp: App {
    @NSApplicationDelegateAdaptor(Delegado.self) private var delegado
    @Estado private var m: Modelo = Guion.activo.map { Modelo(rutaBiblioteca: $0.biblioteca) } ?? Modelo()

    init() {
        // Antes de que exista la aplicación: AppKit lo lee al crearla.
        Self.sinEstadoDeVentanas()
        // Un ensayo con la pantalla bloqueada; si no lo es, nada.
        SinMirar.preparar()
        // Lanzada como ejecutable suelto (swift run, el guion), sin esto no tiene Dock ni barra de menús propia.
        NSApplication.shared.setActivationPolicy(.regular)
        // El dispositivo de la GPU y sus núcleos, en otro hilo desde ya (I13.6, F4: el `warm_up` de Lightcraft, que su app
        // llama al arrancar): si no, la primera vista de la primera foto espera a crearlos.
        if Modelo.gpu { prepararGPU() }
    }

    /// Sin el estado de ventanas que macOS guarda para reabrirlas (22-dic; medido, DT066). Daba dos fallos: AppKit lo guarda
    /// cada 20 s en el hilo principal, preguntando al servidor de ventanas, y paraba un arrastre 15–25 ms (T036); y si quedaba
    /// guardado «sin ventanas», la app lanzada desde el terminal arrancaba sin ninguna (T033). El tamaño y el sitio de cada ventana van
    /// aparte (`NSWindow Frame …`) y se conservan.
    private static func sinEstadoDeVentanas() { UserDefaults.standard.register(defaults: ["ApplePersistence": false]) }

    var body: some Scene {
        Window("CedarLabs", id: "principal") {
            Ventana(m: m)
                .frame(minWidth: 980, minHeight: 640)
                .tint(Tema.cedro)
                .task { if let g = Guion.activo { await g.ejecutar(m) } }
        }
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Importar…") { m.dialogoImportar() }.keyboardShortcut("o")
                Button("Escanear…") { m.abrirEscaner() }.keyboardShortcut("o", modifiers: [.command, .shift])
                Button("Fotos de la cámara…") { m.abrirCamara() }
                Button("Exportar…") { m.abrirHojaExportar() }.keyboardShortcut("e").disabled(!m.hayFoto || m.lote != nil)
                Button(m.tituloComoLaUltimaVez) { Task { await m.exportarComoLaUltimaVez() } }.keyboardShortcut("e", modifiers: [.command, .shift])
                    .disabled(!m.hayFoto || m.lote != nil || m.exportacionRecordada == nil || m.hojaExportar != nil)
                Button(m.fotosElegidas.count > 1 ? "Hoja de contactos de las elegidas…" : "Hoja de contactos del carrete…") {
                    if let h = m.fotosDeLaHojaDeContactos { m.pedirHojaDeContactos(h.fotos, titulo: h.titulo, datos: h.datos) }
                }
                .disabled(m.lote != nil || m.fotosDeLaHojaDeContactos == nil)
                Divider()
                Button("Importar presets de Lightroom…") { m.dialogoImportarPresets() }
            }
            CommandGroup(after: .pasteboard) {
                let _ = (MedidaVistas.menus += 1)
                Button("Copiar la foto") { m.atajoDelVisor { m.copiarFoto() } }.keyboardShortcut("c", modifiers: [.command, .option])
                    .disabled(!m.hayFoto || m.espacio == .fujilink)
                Divider()
                Button(!m.esRevelado ? "Copiar ajustes" : "Copiar ajustes…") { m.copiarAjustes() }.keyboardShortcut("c", modifiers: [.command, .shift])
                    .disabled(!m.hayFoto)
                Button("Pegar ajustes") { m.pegarAjustes() }.keyboardShortcut("v", modifiers: [.command, .shift])
                    .disabled(!m.puedePegar)
                Button(m.tituloPegarAnterior) { m.atajoDelVisor { m.pegarDeLaAnterior() } }.keyboardShortcut("v", modifiers: [.command, .option])
                    .disabled(!m.puedePegarAnterior)
                Button("Elegir las del carrete") { m.elegirLasDelCarrete() }.disabled(m.carreteDeLaActiva == nil)
                Button("Sincronizar ajustes…") { m.pedirSincronizar() }.keyboardShortcut("s", modifiers: [.command, .shift])
                    .disabled(!m.puedeSincronizar)
                Button(m.tituloCorregirElegidas) { m.corregirElegidasComoLaboratorio() }.disabled(!m.puedeCorregirElegidas)
                Button(m.tituloAutomatico(.luz)) { m.atajoDelVisor { m.automaticoEnLasElegidas(.luz) } }
                    .keyboardShortcut("a", modifiers: [.shift]).disabled(!m.puedeAutomatico(.luz))
                Button(m.tituloAutomatico(.balance)) { m.atajoDelVisor { m.automaticoEnLasElegidas(.balance) } }
                    .disabled(!m.puedeAutomatico(.balance))
                Button(m.tituloAutomatico(.luzYBalance)) { m.atajoDelVisor { m.automaticoEnLasElegidas(.luzYBalance) } }
                    .keyboardShortcut("a", modifiers: [.option, .shift]).disabled(!m.puedeAutomatico(.luzYBalance))
                Divider()
                Button("Guardar los ajustes como receta…") { m.pedirGuardarReceta() }.disabled(!m.puedeGuardarReceta)
                Menu(m.tituloAplicarReceta) { MenuRecetas(m: m) }
                    .disabled(m.recetasRevelado.isEmpty || !m.hayFoto)
                Menu("Recetas favoritas") {
                    ForEach(m.recetasRevelado) { r in
                        Toggle(r.nombre, isOn: Binding(get: { r.favorita }, set: { _ in m.alternarFavoritaReceta(r) }))
                    }
                }
                .disabled(m.recetasRevelado.isEmpty)
                Button("Recetas de revelado…") { m.abrirHojaRecetas() }.disabled(m.recetasRevelado.isEmpty)
            }
            CommandMenu("Foto") {
                Button("Anterior") { m.atajoDelVisor { m.moverSeleccion(-1) } }.keyboardShortcut(.leftArrow, modifiers: []).disabled(m.hojaDelante)
                Button("Siguiente") { m.atajoDelVisor { m.moverSeleccion(1) } }.keyboardShortcut(.rightArrow, modifiers: []).disabled(m.hojaDelante)
                Divider()
                MenuElegir(m: m)
                Divider()
                Menu("Mover al carrete") {
                    ForEach(m.carretes) { c in Button(c.name) { m.moverElegidas(aCarrete: c.id) } }
                }
                .disabled(m.carretes.isEmpty || !m.hayFoto)
                Button("Sacar del carrete") { m.moverElegidas(aCarrete: nil) }.disabled(!m.algunaEnCarrete)
                Button("Enseñar en el Finder") { m.enseñarEnElFinder() }.keyboardShortcut("r").disabled(m.originalesALaVista.isEmpty)
                Button("Número del fotograma…") { m.pedirNumero() }.disabled(m.fotoSeleccionada?.roll_id == nil)
                Button(m.tituloDatosFoto) { m.pedirDatosFoto() }.keyboardShortcut("i", modifiers: [.command, .shift]).disabled(m.fotosAMarcar.isEmpty || m.hojaDelante)
                Divider()
                MenuQuitar(m: m)
                Divider()
                Button("Compartir la interpretación con el carrete") { m.compartirConCarrete() }.disabled(!m.puedeCompartir)
                Button("Seguir la interpretación del carrete") { m.seguirCarrete(true) }
                    .disabled(!m.carreteComparte || m.activaSigueCarrete || !m.esRevelado)
                Button("Hacer una excepción del carrete") { m.seguirCarrete(false) }.disabled(!m.carreteComparte || !m.activaSigueCarrete)
                Button("Dejar de compartir la interpretación") { m.dejarDeCompartir() }.disabled(!m.carreteComparte)
                Divider()
                Menu("Versión") {
                    ForEach(m.versiones) { v in
                        Toggle(v.name, isOn: Binding(get: { v.current }, set: { if $0 { m.elegirVersion(v) } }))
                    }
                    Divider()
                    Button("Nueva versión…") { m.pedirNuevaVersion() }
                    Button("Renombrar la versión…") { m.pedirRenombrarVersion() }
                    Menu("Borrar una versión") {
                        ForEach(m.versiones) { v in Button(v.current ? "\(v.name) (la actual)" : v.name) { m.pedirBorrarVersion(v) } }
                    }
                }
                .disabled(!m.puedeVersionar)
                Menu("Historial") {
                    Button("Volver un paso atrás") { m.pasoVecino(-1) }
                    Button("Ir un paso adelante") { m.pasoVecino(1) }
                    Divider()
                    Toggle("Ver la lista en Darkroom", isOn: Binding(get: { m.historialDesplegado }, set: { m.historialDesplegado = $0 }))
                }
                .disabled(!m.puedeVersionar)
                Divider()
                Button("Recortar al fotograma") { m.recortarAlFotograma(desdeElMenu: true) }.disabled(!m.hayFoto || !m.puedeRecortarAlFotograma)
                Button("Restablecer ajustes") { m.restablecer() }.disabled(!m.hayFoto)
                Button("Actualizar al revelado nuevo") { m.actualizarProceso() }.disabled(!m.hayFoto || !m.procesoDeAntes)
            }
            CommandGroup(before: .toolbar) {
                Button("Ajustar a la ventana") { m.zoom(.ajustar) }.keyboardShortcut("0")
                Button("Tamaño real (100 %)") { m.zoom(.cien) }.keyboardShortcut("1")
                MenuVer(m: m)
                Button(m.verAntes ? "Ver el después" : "Ver el antes") { m.atajoDelVisor { m.verAntes.toggle() } }
                    .keyboardShortcut("\\", modifiers: []).disabled(!m.hayFoto || m.hojaDelante)
                Button(m.comparar && !m.apilado ? "Dejar de comparar" : "Antes y después, lado a lado") { m.atajoDelVisor { m.alternarComparar(apilado: false) } }
                    .keyboardShortcut("y", modifiers: []).disabled(!m.hayFoto || m.hojaDelante)
                Button(m.comparar && m.apilado ? "Dejar de comparar" : "Antes y después, uno encima del otro") { m.atajoDelVisor { m.alternarComparar(apilado: true) } }
                    .keyboardShortcut("y", modifiers: [.option]).disabled(!m.hayFoto || m.hojaDelante)
                Button(m.fija == nil ? "Fijar al lado y comparar" : "Soltar la foto fija") { m.atajoDelVisor { m.alternarFija() } }
                    .keyboardShortcut("c", modifiers: []).disabled(!m.puedeFijar || m.espacio == .fujilink || m.hojaDelante)
                Button(m.viendoElegidas ? "Volver a la rejilla" : "Ver las elegidas") { m.atajoDelVisor { m.alternarElegidas() } }
                    .keyboardShortcut("n", modifiers: []).disabled(!m.puedeVerElegidas || m.hojaDelante)
                Button("Cambiar la fija por la otra") { m.atajoDelVisor { m.cambiarDeLado() } }.disabled(m.fija == nil || m.hojaDelante)
                Button(m.fijaEncima ? "Las dos, lado a lado" : "Las dos, una encima de otra") { m.atajoDelVisor { m.fijaEncima.toggle() } }.disabled(m.fija == nil || m.hojaDelante)
                Button("Ésta es mejor: fijarla y ver la siguiente") { m.atajoDelVisor { m.quedarseConLaActiva() } }.disabled(m.fija == nil || m.hojaDelante)
                Button(m.marcaRecorte ? "Quitar la marca de recorte" : "Marcar el recorte") { m.atajoDelVisor { m.marcaRecorte.toggle() } }
                    .keyboardShortcut("j", modifiers: []).disabled(!m.hayFoto || m.hojaDelante)
                Divider()
                // La herramienta de recorte (I13.5, G3, DT046), con las teclas de Lightcraft; las de una letra, sólo con ella
                // abierta (si no, O, A y X serían de otra cosa).
                Button(m.herramientaRecorte ? "Cerrar la herramienta de recorte" : "Recortar y enderezar") {
                    m.atajoDelVisor { m.herramientaRecorte.toggle() }
                }
                .keyboardShortcut("r", modifiers: []).disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Button(m.herramientaRetocar ? "Cerrar la herramienta de retocar" : "Quitar motas y retocar") {
                    m.atajoDelVisor { m.herramientaRetocar.toggle() }
                }
                .keyboardShortcut("q", modifiers: []).disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Button(m.herramientaLineas ? "Dejar de dibujar las líneas de la perspectiva" : "Enderezar la perspectiva con líneas") {
                    m.atajoDelVisor { if m.herramientaLineas { m.herramientaLineas = false } else { m.perspectivaGuiada() } }
                }
                .keyboardShortcut("t", modifiers: [.shift]).disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Button(m.cuentagotas != nil && m.cuentagotas == m.cuentagotasDelColor ? "Soltar el cuentagotas" : "Elegir un gris con el cuentagotas") {
                    m.atajoDelVisor { m.alternarCuentagotasDelColor() }
                }
                .keyboardShortcut("w", modifiers: []).disabled(m.cuentagotasDelColor == nil || m.espacio != .darkroom || m.hojaDelante)
                Button("Hecho") { m.atajoDelVisor { m.recorteHecho() } }
                    .keyboardShortcut(.return, modifiers: []).disabled(!m.herramientaRecorte || m.hojaDelante)
                // La O es de la guía con el recorte abierto y, si no, de la máscara elegida, como en Lightcraft.
                Button(m.herramientaRecorte ? "Cambiar la guía" : m.verMascara ? "Dejar de ver dónde llega la máscara" : "Ver dónde llega la máscara") {
                    m.atajoDelVisor { if m.herramientaRecorte { m.siguienteGuia() } else { m.verMascara.toggle() } }
                }
                .keyboardShortcut("o", modifiers: []).disabled((!m.herramientaRecorte && !m.manosMascara) || m.hojaDelante)
                Button("Orientación de la guía") { m.atajoDelVisor { m.siguienteOrientacionGuia() } }
                    .keyboardShortcut("o", modifiers: [.shift]).disabled(!m.herramientaRecorte || m.hojaDelante)
                // La A es de la proporción con el recorte abierto y, al retocar, de las motas, como en Lightcraft.
                Button(!m.herramientaRetocar ? "Bloquear la proporción" : m.verMotas ? "Dejar de ver las motas en blanco" : "Ver las motas en blanco") {
                    m.atajoDelVisor {
                        if m.herramientaRetocar { m.alternarMotas() } else {
                            m.ordenRecorte("crop.aspect", ["aspect": "toggle"], nombre: "Bloquear la proporción")
                        }
                    }
                }
                .keyboardShortcut("a", modifiers: []).disabled((!m.herramientaRecorte && !m.herramientaRetocar) || m.hojaDelante)
                Button("Girar la proporción") { m.atajoDelVisor { m.ordenRecorte("crop.rotateAspect", nombre: "Girar la proporción") } }
                    .keyboardShortcut("x", modifiers: []).disabled(!m.herramientaRecorte || m.hojaDelante || m.vistaRecorte?.proporcion == nil)
                Button("Girar a la izquierda") { m.atajoDelVisor { m.ordenRecorte("photo.rotateLeft", nombre: "Girar a la izquierda") } }
                    .keyboardShortcut("[").disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Button("Girar a la derecha") { m.atajoDelVisor { m.ordenRecorte("photo.rotateRight", nombre: "Girar a la derecha") } }
                    .keyboardShortcut("]").disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Button("Restablecer el recorte") { m.atajoDelVisor { m.ordenRecorte("crop.reset", nombre: "Restablecer el recorte") } }
                    .keyboardShortcut("r", modifiers: [.command, .option]).disabled(!m.hayFoto || !m.esRevelado || m.hojaDelante)
                Divider()
                Button("Muestras de presets y recetas") { m.abrirMuestras() }.keyboardShortcut("m", modifiers: [.command, .shift])
                Divider()
                // ⌥⌘ y el sitio de cada una en la barra.
                ForEach(Array(Modelo.Espacio.allCases.enumerated()), id: \.element) { i, e in
                    Button(e.rawValue) { m.espacio = e }.keyboardShortcut(KeyEquivalent(Character("\(i + 1)")), modifiers: [.command, .option])
                }
                Divider()
            }
        }
        // El escáner (B2, DT063), en su ventana como Epson Scan: la abre `m.abrirEscaner()` (Studio, el menú, el guion).
        Window("Escanear", id: "escaner") { VentanaEscaner(m: m) }
        // Qué hace cada preset y cada receta, sin abrir una foto (T055): la abre `m.abrirMuestras()`.
        Window("Muestras de presets y recetas", id: "muestras") { VentanaMuestras(m: m).tint(Tema.cedro) }
            .defaultSize(width: 1180, height: 780)
    }
}

final class Delegado: NSObject, NSApplicationDelegate {
    /// El modelo de la ventana, para lo que llega por la cadena de respondedores sin que nadie más lo atienda.
    @MainActor static weak var modelo: Modelo?

    /// ⌘A («Seleccionar todo») cuando no lo atiende antes un campo de texto: el delegado de la app es el último de la cadena
    /// de respondedores, así que un campo con el foco sigue eligiendo su texto (I13.3, E3).
    /// Con una hoja abierta, ⌘A es de la hoja: si llega hasta aquí (ningún campo lo atendió, o la app no era la activa y no
    /// había ventana clave; medido en el guion el 18-dic), no toca las fotos de detrás.
    @MainActor @objc func selectAll(_ sender: Any?) {
        guard !NSApp.windows.contains(where: { $0.attachedSheet != nil }) else { return }
        Delegado.modelo?.elegirTodas()
    }

    func applicationDidFinishLaunching(_ n: Notification) {
        NSApp.activate()
        // Si la ventana no llega, el guion lo dice en vez de esperar hasta el tope de quien lo lanzó (15-dic: 240 s sin
        // una línea, porque AppKit tomó un argumento suelto por un documento y SwiftUI no abrió la ventana).
        if Guion.activo != nil {
            // T033 (19-dic, sin causa): dos lanzamientos seguidos desde el terminal dejaron la ventana creada y fuera de
            // pantalla (CGWindowList: existía, «en pantalla: no»; con `open`, sí salía), y después volvió a salir sola, también
            // sin esto (control negativo). Por si vuelve: el guion la pone delante sin quitarle el foco a nadie; que lo arregle
            // está sin probar.
            for espera in [0.2, 0.5, 1.0, 2.0, 4.0] {
                DispatchQueue.main.asyncAfter(deadline: .now() + espera) {
                    for w in NSApp.windows where !w.isVisible && !w.isSheet && w.styleMask.contains(.titled) { w.orderFrontRegardless() }
                }
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 10) {
                if NSApp.windows.allSatisfy({ !$0.isVisible }) {
                    Guion.traza("FALLA: a los 10 s no hay ninguna ventana visible")
                    exit(2)
                }
            }
        }
    }
    /// La copia de hoy de la biblioteca, también en una app que se queda abierta días (T090). El guion la pide él.
    func applicationDidBecomeActive(_ n: Notification) {
        guard Guion.activo == nil else { return }
        Task { await Delegado.modelo?.copiarBibliotecaSiToca() }
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { true }

    /// Al salir, nada dentro del driver de la GPU: una vista o un `prepararGPU` a medias revientan allí si el proceso acaba
    /// (Lightcraft #620; I13.6, F4).
    func applicationWillTerminate(_ n: Notification) {
        // La sesión con el escáner, cerrada: si no, el driver la da por ocupada hasta que caduca.
        // Y la cámara se despide: se queda esperando si no se le dice nada.
        MainActor.assumeIsolated {
            Delegado.modelo?.escaner?.scanner.close()
            Delegado.modelo?.camara.enlace?.closeNow()
            // Todo en un fichero: si no se puede, sigue entero en su auxiliar y se junta al abrir.
            try? Delegado.modelo?.biblioteca?.juntar()
        }
        cerrarGPU()
    }
}

/// Las otras ventanas, cuando el modelo las pide. Aparte de `Ventana`: con una más, el compilador no podía con su cuerpo.
private struct AbreVentanas: ViewModifier {
    @Bindable var m: Modelo
    @Environment(\.openWindow) private var abrir

    func body(content: Content) -> some View {
        content
            .onChange(of: m.hojaEscaner) { _, v in if v { abrir(id: "escaner"); m.hojaEscaner = false } }
            .onChange(of: m.hojaMuestras) { _, v in if v { abrir(id: "muestras"); m.hojaMuestras = false } }
    }
}

/// Lo que se acaba de hacer, dicho un momento abajo.
struct NotaBreve: View {
    let texto: String
    var body: some View {
        Text(texto).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle).padding(.horizontal, 12).padding(.vertical, 6)
            .background(.black.opacity(0.7), in: Capsule()).foregroundStyle(.white).padding(14).allowsHitTesting(false)
    }
}

struct Ventana: View {
    @Bindable var m: Modelo

    @ViewBuilder private var espacio: some View {
        switch m.espacio {
        case .fujilink: PestanaCamara(m: m)
        case .studio: Studio(m: m)
        case .darkroom: Darkroom(m: m)
        }
    }

    @Environment(\.undoManager) private var undo
    @Estado private var columnas = NavigationSplitViewVisibility.automatic

    var body: some View {
        NavigationSplitView(columnVisibility: Binding(get: { m.soloSeVe ? .detailOnly : columnas }, set: { if !m.soloSeVe { columnas = $0 } })) {
            // Por carretes, como Studio y la tira (§7.1, E7): cada uno con sus fotogramas por número, y las sueltas al final.
            List(selection: Binding(get: { m.seleccion }, set: { id in m.elegirEnLaBarra(id) })) {
                ForEach(m.gruposBarra) { g in
                    Section {
                        ForEach(g.fotos) { f in
                            Label(f.number.map { "\($0) · \(f.nombre)" } ?? f.nombre,
                                  systemImage: f.has_edit ? "slider.horizontal.3" : "photo").tag(f.id)
                        }
                    } header: {
                        if g.id != nil { Label(g.titulo, systemImage: "film") } else { Text(g.titulo) }
                    }
                }
            }
            .safeAreaInset(edge: .top) {
                HStack(spacing: 8) {
                    Simbolo().frame(width: 34, height: 22)
                    Text("CedarLabs").font(.headline)
                    Spacer()
                }
                .padding(.horizontal, 14).padding(.top, 6)
            }
            .safeAreaInset(edge: .bottom) {
                if m.filtro.activo {
                    HStack { LetreroFiltro(m: m); Spacer() }.padding(.horizontal, 14).padding(.vertical, 8).background(.bar)
                }
            }
            .navigationSplitViewColumnWidth(min: 180, ideal: 220)
        } detail: {
            VStack(spacing: 0) {
                espacio.overlay(alignment: .bottom) { if let t = m.nota { NotaBreve(texto: t) } }
                if !m.soloSeVe { BarraVarias(m: m) }
                // En la de la cámara, sin la tira: abajo están la carpeta y los botones de copiar.
                if m.mostrarTira && !m.soloSeVe && !m.fotos.isEmpty && m.espacio != .fujilink { Divider(); Tira(m: m) }
                BarraCamara(m: m)
                BarraLote(m: m)
                BarraDeMedida(m: m)
            }
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Picker("Espacio", selection: $m.espacio) {
                        ForEach(Modelo.Espacio.allCases) { Text($0.rawValue).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .frame(width: 330)
                }
                ToolbarItemGroup {
                    if m.espacio == .darkroom {
                        Button { m.zoom(.ajustar) } label: { Label("Ajustar", systemImage: "arrow.down.right.and.arrow.up.left") }
                            .help("Ajustar a la ventana (⌘0)").disabled(!m.hayFoto)
                        Button { m.zoom(.cien) } label: { Label("100 %", systemImage: "1.magnifyingglass") }
                            .help("Tamaño real (⌘1)").disabled(!m.hayFoto)
                        Toggle(isOn: Binding(get: { m.comparar }, set: { _ in m.alternarComparar(apilado: m.comparar && m.apilado) })) { Label("Comparar", systemImage: "rectangle.split.2x1") }
                            .help("Antes y después, lado a lado (Y)").disabled(!m.hayFoto)
                        Toggle(isOn: Binding(get: { m.fija != nil }, set: { _ in m.alternarFija() })) { Label("Fijar al lado", systemImage: "pin") }
                            .help("Deja esta foto \(m.sitioFija) y ajusta otra \(m.sitioActiva) (C)").disabled(!m.puedeFijar)
                        Toggle(isOn: $m.mostrarInspector) { Label("Inspector", systemImage: "sidebar.right") }
                    }
                    if m.espacio != .fujilink {
                        Toggle(isOn: $m.mostrarTira) { Label("Tira", systemImage: "film") }.help("Mostrar la tira de fotogramas")
                    }
                }
            }
        }
        // Con sólo la foto, sin letra: SwiftUI vuelve a poner el título aunque la ventana lo esconda (visto el 24-dic).
        .navigationTitle(m.tituloVentana)
        .navigationSubtitle(m.subtituloVentana)
        .background(VentanaDeLaApp(m: m, enNegro: m.soloSeVe))
        .onAppear { m.undoManager = undo; Delegado.modelo = m }
        .task { await m.cargarPresetsImportados() }
        .onChange(of: undo) { _, u in m.undoManager = u }
        .onChange(of: m.hojaDelante) { _, delante in if !delante { Modelo.ponerMenusAlDia() } }
        .onAppear { m.vigilarTeclas(); m.vigilarTeclasQueSuben() }
        .onDisappear { m.dejarLaCamara() }  // con la ventana cerrada nadie la mira
        .modifier(AbreVentanas(m: m))
        .modifier(CuidaBiblioteca(m: m))
        .modifier(PreguntaQuitar(m: m))
        .modifier(EscribeDatos(m: m))
        .sheet(isPresented: Binding(get: { m.hojaNumero != nil }, set: { if !$0 { m.hojaNumero = nil } })) { HojaNumero(m: m) }
        .sheet(isPresented: Binding(get: { m.hojaProporcion != nil }, set: { if !$0 { m.hojaProporcion = nil } })) { HojaProporcion(m: m) }
        .sheet(isPresented: Binding(get: { m.hojaVersion != nil }, set: { if !$0 { m.hojaVersion = nil } })) { HojaVersion(m: m) }
        .sheet(isPresented: Binding(get: { m.hojaMascara != nil }, set: { if !$0 { m.hojaMascara = nil } })) { HojaMascara(m: m) }
        // En la ventana, no en el Darkroom: las versiones se piden también desde Studio, con el inspector oculto (E5).
        .confirmationDialog(
            "¿Borrar la versión «\(m.versionABorrar?.name ?? "")»?",
            isPresented: Binding(get: { m.versionABorrar != nil }, set: { if !$0 { m.versionABorrar = nil } }),
            presenting: m.versionABorrar
        ) { v in
            Button("Borrar la versión", role: .destructive) { m.borrarVersion(v) }
            Button("Cancelar", role: .cancel) { m.versionABorrar = nil }
        } message: { _ in
            Text("Se pierde su revelado. El original y las demás versiones no cambian.")
        }
        // La hoja de exportar, en la ventana: se exportan también las elegidas en Studio (X6).
        .sheet(isPresented: Binding(get: { m.hojaExportar != nil }, set: { if !$0 { m.hojaExportar = nil } })) { HojaExportar(m: m) }
        // La hoja de grupos, en la ventana y no en el Darkroom: sincronizar se pide también desde Studio (E3).
        .sheet(isPresented: Binding(get: { m.eligiendoGrupos }, set: { if !$0 { m.cerrarHojaGrupos() } })) { HojaCopiar(m: m) }
        // Renombrar y borrar recetas de revelado (X7).
        .sheet(isPresented: Binding(get: { m.hojaRecetas != nil }, set: { if !$0 { m.hojaRecetas = nil } })) { HojaRecetas(m: m) }
        // Un aviso cada vez, en cola (T024): el cierre de la hoja y su botón cierran sólo el que enseñaba.
        .alert("CedarLabs", isPresented: Binding(get: { m.avisoVisible != nil },
                                                 set: { if !$0, let v = m.avisoVisible { m.cerrarAviso(v.id) } })) {
            let id = m.avisoVisible?.id
            Button("Vale") { if let id { m.cerrarAviso(id) } }
        } message: { Text(m.avisoVisible?.texto ?? "") }
    }
}
