import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Lo que se pregunta antes de quitar fotos de la biblioteca.
struct PeticionQuitar: Equatable {
    let fotos: [Foto]
    /// Se pidió quitar las descartadas, y no las elegidas.
    let descartadas: Bool

    var titulo: String {
        if descartadas { return fotos.count == 1 ? "¿Quitar la foto descartada?" : "¿Quitar las \(fotos.count) fotos descartadas?" }
        return fotos.count == 1 ? "¿Quitar «\(fotos[0].nombre)» de la biblioteca?" : "¿Quitar \(fotos.count) fotos de la biblioteca?"
    }

    var boton: String { fotos.count == 1 ? "Quitar la foto" : "Quitar las \(fotos.count) fotos" }

    var mensaje: String {
        "\(fotos.count == 1 ? "Su fichero no se toca: sigue" : "Sus ficheros no se tocan: siguen") en el disco. "
            + "Con ⌘Z vuelve\(fotos.count == 1 ? "" : "n") con sus ajustes, y también si la\(fotos.count == 1 ? "" : "s") importas otra vez."
    }
}

/// La búsqueda en marcha de los originales que faltan.
struct BusquedaEnCurso {
    /// «Fotos», entre comillas, o «los demás discos».
    let donde: String
    var vistos = 0
    let trabajo: Task<Void, Never>
}

/// Quitar fotos de la biblioteca y volver a encontrar las que se movieron (T082, DT113). Los ficheros no se tocan.
extension Modelo {
    /// Con un lote en marcha no se quita nada: puede estar leyendo esas fotos.
    var puedeQuitar: Bool { !fotosAMarcar.isEmpty && lote == nil && medidaEnLote == nil }
    var descartadas: [Foto] { ordenStudio.filter { $0.flag == .descartada } }

    /// En Studio, las elegidas; en Darkroom, la que se ve.
    func pedirQuitar() {
        guard puedeQuitar, !hojaDelante else { return }
        quitarPendiente = PeticionQuitar(fotos: fotosAMarcar, descartadas: false)
    }

    func pedirQuitarDescartadas() {
        guard !descartadas.isEmpty, lote == nil, medidaEnLote == nil, !hojaDelante else { return }
        quitarPendiente = PeticionQuitar(fotos: descartadas, descartadas: true)
    }

    /// Las quita, en un paso de deshacer, y pasa a la siguiente que se ve.
    func quitar(_ ids: [Foto.ID]) {
        quitarPendiente = nil
        guard let b = biblioteca, !ids.isEmpty else { return }
        // También al rehacer: un lote en marcha puede estar leyéndolas.
        guard lote == nil, medidaEnLote == nil else {
            aviso = "No se quitó ninguna foto: hay un lote en marcha."
            return
        }
        dejarLaPulsacion()  // lo que se estuviera moviendo, guardado antes: vuelve con ello
        let suyas = Set(ids), antes = fotos.filter { suyas.contains($0.id) }, seguian = Set(ids.filter { siguen[$0] == true })
        let e = Eleccion(activa: activaPedida, elegidas: elegidas).alQuitar(suyas, orden: ordenStudio, filtro: filtro)
        do { try b.quitar(fotos: ids) } catch {
            aviso = "No se quitó ninguna foto: \(frase(error))"
            return
        }
        recargarBiblioteca()
        if let f = fija, suyas.contains(f.id) { soltarFija() }
        for i in ids { miniaturas[i] = nil }
        faltan.subtract(suyas)
        elegidas = e.elegidas
        if let a = e.activa { if a != seleccion { abrirDespues(a) } } else { cerrarFoto() }
        let nombre = ids.count == 1 ? "Quitar la foto" : "Quitar \(ids.count) fotos"
        registrarQuitar(nombre) { $0.devolver(antes, seguian: seguian) }
    }

    private func devolver(_ antes: [Foto], seguian: Set<Foto.ID>) {
        guard let b = biblioteca else { return }
        let ids = antes.map(\.id), vuelven: [Foto]
        do { vuelven = try b.devolver(fotos: ids) } catch {
            aviso = "No se pudieron devolver las fotos: \(frase(error))"
            return
        }
        recargarBiblioteca()
        entran(vuelven)
        cargarMiniaturas()
        mirarOriginales()
        elegidas = Set(ids)
        if let primera = ordenStudio.first(where: { elegidas.contains($0.id) }) { abrirDespues(primera.id) }
        if let a = avisoAlDevolver(antes: antes, ahora: vuelven, seguian: seguian, siguen: Set(ids.filter { siguen[$0] == true })) { aviso = a }
        registrarQuitar(ids.count == 1 ? "Quitar la foto" : "Quitar \(ids.count) fotos") { $0.quitar(ids) }
    }

    /// Con el destino de la biblioteca, cuyos pasos no se vacían al cambiar de foto (DT034).
    private func registrarQuitar(_ nombre: String, _ paso: @escaping @MainActor (Modelo) -> Void) {
        undoManager?.registerUndo(withTarget: deshacerBiblioteca) { [weak self] _ in MainActor.assumeIsolated { if let self { paso(self) } } }
        undoManager?.setActionName(nombre)
    }

    /// ⌫ en Studio, donde lo elegido son fotos: en Darkroom es de los puntos, las motas y las máscaras.
    func teclaQuitar(_ e: NSEvent) -> Bool {
        guard espacio == .studio, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil, [51, 117].contains(e.keyCode),
              e.modifierFlags.isDisjoint(with: [.command, .option, .control, .shift]) else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        if !e.isARepeat { pedirQuitar() }
        return true
    }

    // MARK: Los originales que faltan

    /// Mira en el disco qué originales no están, sin parar la ventana. Al reaparecer uno (se conectó su disco), su miniatura se carga y,
    /// si es la foto activa, se abre.
    func mirarOriginales() {
        mirada?.cancel()
        let lista = fotos
        mirada = Task {
            let f = await Task.detached(priority: .utility) { OriginalesQueFaltan.faltan(lista) }.value
            guard !Task.isCancelled else { return }
            let ahora = f.intersection(fotos.map(\.id)), vuelven = faltan.subtracting(ahora)
            if faltan != ahora { faltan = ahora }
            guard !vuelven.isEmpty else { return }
            cargarMiniaturas()
            if let s = seleccion, vuelven.contains(s), !hayFoto { await seleccionar(s) }
        }
    }

    /// Las que faltan, en el orden de Studio.
    var fotosQueFaltan: [Foto] { ordenStudio.filter { faltan.contains($0.id) } }

    func pedirCarpetaDeLosQueFaltan() {
        guard busqueda == nil, !faltan.isEmpty else { return }
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = true
        p.allowsMultipleSelection = false
        p.prompt = "Buscar aquí"
        p.message = faltan.count == 1
            ? "¿Dónde está ahora «\(fotosQueFaltan[0].nombre)»? Elige su carpeta, o una que la contenga."
            : "¿Dónde están ahora las \(faltan.count) fotos que faltan? Elige una carpeta que las contenga: se mira también dentro de las suyas."
        guard p.runModal() == .OK, let u = p.url else { return }
        buscarOriginales(en: u)
    }

    /// Busca en una carpeta todas las que faltan, sin parar la ventana. Con un fichero, en la suya.
    func buscarOriginales(en u: URL) {
        let carpeta = u.hasDirectoryPath ? u : u.deletingLastPathComponent(), nombre = carpeta.lastPathComponent
        buscarOriginales("«\(nombre)»", { r, lista in r.resumen(faltan: lista, en: nombre) }) { lista, b, avance, parar in
            OriginalesQueFaltan.buscar(lista, en: carpeta, biblioteca: b, avance: avance, parar: parar)
        }
    }

    /// Las busca en su misma ruta de los demás discos (T101).
    func buscarEnLosDemasDiscos() {
        buscarOriginales("los demás discos", { r, lista in
            let suyos = Set(lista.compactMap { OriginalesQueFaltan.partida($0.path)?.raiz })
            let nombres = OriginalesQueFaltan.discos().filter { !(suyos.count == 1 && suyos.contains($0.standardizedFileURL.path)) }
            return r.resumen(faltan: lista, enDiscos: nombres.map { FileManager.default.displayName(atPath: $0.path) })
        }) { lista, b, avance, parar in
            OriginalesQueFaltan.buscar(lista, enDiscos: OriginalesQueFaltan.discos(), biblioteca: b, avance: avance, parar: parar)
        }
    }

    private func buscarOriginales(_ donde: String, _ resumen: @escaping @MainActor (BusquedaOriginales, [Foto]) -> String,
                                  _ buscar: @escaping @Sendable ([Foto], BibliotecaMotor, (Int) -> Void, () -> Bool) -> BusquedaOriginales) {
        guard busqueda == nil, let b = biblioteca else { return }
        let lista = fotosQueFaltan
        guard !lista.isEmpty else { return }
        let trabajo = Task {
            let (avances, manda) = AsyncStream.makeStream(of: Int.self, bufferingPolicy: .bufferingNewest(1))
            let tarea = Task.detached(priority: .userInitiated) {
                defer { manda.finish() }
                return buscar(lista, b, { manda.yield($0) }, { Task.isCancelled })
            }
            let r = await withTaskCancellationHandler {
                for await n in avances { busqueda?.vistos = n }
                return await tarea.value
            } onCancel: { tarea.cancel() }
            acabarBusqueda(r, resumen(r, lista))
        }
        busqueda = BusquedaEnCurso(donde: donde, trabajo: trabajo)
    }

    func pararBusqueda() { busqueda?.trabajo.cancel() }

    private func acabarBusqueda(_ r: BusquedaOriginales, _ dicho: String) {
        busqueda = nil
        ultimaBusqueda = r
        recargarBiblioteca()
        let halladas = Set(r.encontradas.map(\.id))
        faltan.subtract(halladas)
        cargarMiniaturas()
        if let s = seleccion, halladas.contains(s) { abrirDespues(s) }
        aviso = dicho
    }
}

/// En Studio: cuántas faltan, y buscarlas.
struct LetreroFaltan: View {
    var m: Modelo

    var body: some View {
        if let b = m.busqueda {
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                Text("Buscando en \(b.donde): \(b.vistos) ficheros").monospacedDigit()
                Button("Parar") { m.pararBusqueda() }.controlSize(.small)
            }
        } else if !m.faltan.isEmpty {
            HStack(spacing: 10) {
                Label(m.faltan.count == 1 ? "Falta el original de una foto: no está donde estaba." : "Faltan los originales de \(m.faltan.count) fotos: no están donde estaban.",
                      systemImage: "questionmark.folder")
                Button("Buscar…") { m.pedirCarpetaDeLosQueFaltan() }.controlSize(.small)
                Button("En los demás discos") { m.buscarEnLosDemasDiscos() }.controlSize(.small)
                    .help("Mira si están en la misma carpeta de otro disco conectado, o del mismo con otro nombre.")
            }
            .help("Si están en un disco externo, conéctalo. Si se movieron o cambiaron de nombre, elige la carpeta donde están: se reconocen por su contenido.")
        }
    }
}

/// En el visor, en vez de la foto cuyo original no está.
struct FaltaOriginal: View {
    var m: Modelo
    let foto: Foto

    var body: some View {
        VStack(spacing: 14) {
            Image(systemName: "questionmark.folder").font(.system(size: 44)).foregroundStyle(.white.opacity(0.6))
            Text("El original de «\(foto.nombre)» no está donde estaba").font(.title3).foregroundStyle(.white.opacity(0.85))
            Text((foto.path as NSString).deletingLastPathComponent).font(.callout).foregroundStyle(.white.opacity(0.6)).textSelection(.enabled)
            Text("Sus ajustes están guardados. Si está en un disco externo, conéctalo; si se movió o cambió de nombre, busca su carpeta.")
                .font(.callout).foregroundStyle(.white.opacity(0.6)).multilineTextAlignment(.center).frame(maxWidth: 460)
            if let b = m.busqueda {
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small)
                    Text("Buscando en \(b.donde): \(b.vistos) ficheros").monospacedDigit().foregroundStyle(.white.opacity(0.85))
                    Button("Parar") { m.pararBusqueda() }
                }
            } else {
                HStack(spacing: 12) {
                    Button("Buscar…") { m.pedirCarpetaDeLosQueFaltan() }.keyboardShortcut(.defaultAction)
                    Button("En los demás discos") { m.buscarEnLosDemasDiscos() }
                    Button("Quitar de la biblioteca…") { m.pedirQuitar() }.disabled(!m.puedeQuitar)
                }
                .controlSize(.large)
            }
        }
        .padding(30)
    }
}

/// «Foto ▸ Quitar…». Como las de elegir, ⌫ va en el nombre y no como atajo: se llevaría la tecla de borrar de los campos.
struct MenuQuitar: View {
    var m: Modelo

    var body: some View {
        Button(m.fotosAMarcar.count > 1 ? "Quitar las \(m.fotosAMarcar.count) elegidas de la biblioteca…" : "Quitar de la biblioteca…") { m.pedirQuitar() }
            .disabled(!m.puedeQuitar || m.hojaDelante)
            .help(m.espacio == .studio ? "También con ⌫. El fichero no se toca." : "El fichero no se toca.")
        Button(m.descartadas.isEmpty ? "Quitar las descartadas…" : "Quitar las descartadas (\(m.descartadas.count))…") { m.pedirQuitarDescartadas() }
            .disabled(m.descartadas.isEmpty || m.lote != nil || m.medidaEnLote != nil || m.hojaDelante)
        Button("Buscar los originales que faltan…") { m.pedirCarpetaDeLosQueFaltan() }
            .disabled(m.faltan.isEmpty || m.busqueda != nil || m.hojaDelante)
        Button("Buscarlos en los demás discos") { m.buscarEnLosDemasDiscos() }
            .disabled(m.faltan.isEmpty || m.busqueda != nil || m.hojaDelante)
    }
}

/// La pregunta antes de quitar, en la ventana: se pide desde Studio y desde Darkroom.
struct PreguntaQuitar: ViewModifier {
    var m: Modelo

    func body(content: Content) -> some View {
        content
            .confirmationDialog(m.quitarPendiente?.titulo ?? "", isPresented: Binding(get: { m.quitarPendiente != nil }, set: { if !$0 { m.quitarPendiente = nil } }),
                                presenting: m.quitarPendiente) { p in
                Button(p.boton) { m.quitar(p.fotos.map(\.id)) }.keyboardShortcut(.defaultAction)
                Button("Cancelar", role: .cancel) { m.quitarPendiente = nil }
            } message: { p in Text(p.mensaje) }
            .task { m.mirarOriginales() }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in m.mirarOriginales() }
            // Al conectar o quitar un disco, sin esperar a volver a la app.
            .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didMountNotification)) { _ in m.mirarOriginales() }
            .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didUnmountNotification)) { _ in m.mirarOriginales() }
            .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didRenameVolumeNotification)) { _ in m.mirarOriginales() }
    }
}
