import AppKit
import CedarKit
import Observation
import SwiftUI
import CedarScanUI

/// El estado de la ventana: biblioteca, foto abierta, su documento de edición y lo que se ve. Todo en el hilo principal;
/// el cálculo va al `Revelador` (otro hilo) y vuelve con `await` (§36.20).
/// B4: lo que enseña un deslizador del revelado, una celda observable por control. Cada deslizador lee sólo la suya y el
/// documento las pone al día al cambiar (también al deshacer), avisando sólo a las que cambian: así mover uno no vuelve a
/// evaluar los demás (T036: se evaluaban los 11 visibles en cada paso).
@MainActor @Observable final class CeldaControl {
    var valor: Double
    var activo: Bool
    init(valor: Double, activo: Bool) {
        self.valor = valor
        self.activo = activo
    }
}

@MainActor @Observable
final class Modelo {
    /// En el orden de las pestañas, que es el del trabajo: de la cámara, del escáner y a revelar.
    enum Espacio: String, CaseIterable, Identifiable {
        case fujilink = "Fujilink", studio = "Studio", darkroom = "Darkroom"
        var id: String { rawValue }
    }
    enum Zoom: Equatable { case ajustar, cien }

    var espacio: Espacio = .darkroom
    var fotos: [Foto] = []
    /// Los carretes de la biblioteca, del más reciente al más antiguo (I13.3, E1).
    var carretes: [Carrete] = []
    /// La hoja de un carrete abierta: uno nuevo o uno que existe (E1).
    var hojaCarrete: BorradorCarrete?
    /// El escáner (B2, DT063): la ventana de CedarScan, creada la primera vez que se abre y viva mientras la app.
    var escaner: AppModel?
    var hojaEscaner = false
    /// La cámara (T059, `ModeloCamara.swift`): la conexión de Fujilink, creada la primera vez que se abre su pestaña.
    let camara = FotosDeLaCamara()
    /// La ventana de muestras (T055): qué enseña, y la petición de abrirla.
    let muestras = ModeloMuestras()
    var hojaMuestras = false
    /// El carrete en el que entran los escaneos; `nil`, sueltos.
    var carreteEscaneo: Int64?
    /// El carrete que se va a borrar, mientras se pide confirmación (§33).
    var carreteABorrar: Carrete?
    /// La hoja del número de un fotograma (E2).
    var hojaNumero: BorradorNumero?
    /// La hoja de una versión: una nueva o un nombre nuevo (E5).
    var hojaVersion: BorradorVersion?
    /// La versión que se va a borrar, mientras se pide confirmación (§33, E5).
    var versionABorrar: VersionFoto?
    /// La hoja de exportar abierta (I13.4, X6).
    var hojaExportar: BorradorExportacion?
    /// Las recetas de revelado propias (X7), y la hoja que las renombra y borra.
    var recetasRevelado: [RecetaRevelado] = []
    /// Los presets de fábrica favoritos (I13.4, X9, DT043), por su id y en el orden de su lista; se guardan en la biblioteca.
    var presetsFavoritos: [String] = []
    var hojaRecetas: BorradorRecetas?
    /// La hoja de grupos en modo «Guardar como receta» (X7): el nombre y el error se quedan en la hoja.
    var guardandoReceta = false
    var nombreReceta = ""
    var errorReceta: String?
    /// El lote que se exporta, con su progreso; `nil` si no hay ninguno.
    var lote: LoteEnCurso?
    /// Cuántas fotos del lote van hechas, aparte de `lote` (T037): sólo la lee la barra del lote. Dentro de `lote`, cada
    /// avance cambiaba `lote` y SwiftUI rehacía todo lo que lo lee, el inspector entero incluido, cada 100 ms.
    var loteHechas = 0
    /// El informe del último lote exportado.
    var ultimoLote: InformeLote?
    /// La receta y la carpeta de la última exportación: la hoja vuelve a ellas.
    var ultimaRecetaExportacion: String?
    var ultimaCarpetaExportacion: URL?
    var seleccion: Foto.ID?
    /// Las fotos elegidas en Studio (E2): la activa (`seleccion`) y las que se le añaden con ⌘ o ⇧. Elegir otra foto
    /// cualquiera que no esté entre ellas las deja en esa sola.
    var elegidas: Set<Foto.ID> = []
    /// Las celdas de los deslizadores del revelado, por control (B4); fuera de la observación del modelo: cada deslizador
    /// observa sólo la suya.
    @ObservationIgnored private var celdas: [String: CeldaControl] = [:]
    /// El control del inspector que mueven las flechas (T046; `ModeloFlechas.swift`), su marca, quien escucha las teclas y la
    /// pulsación en curso. Se cambia con `elegirControl`.
    var controlElegido: String?
    /// El que se eligió con ↑ o ↓, para llevarlo a la vista.
    var controlATraer: String?
    @ObservationIgnored var marcas: [String: MarcaControl] = [:]
    @ObservationIgnored var monitorFlechas: Any?
    /// Las filas de los controles, para saber en cuál cae un clic, y quien escucha los clics.
    @ObservationIgnored let filas = NSHashTable<FilaDeControl.Vista>.weakObjects()
    @ObservationIgnored var monitorClics: Any?
    @ObservationIgnored var monitorTeclas: Any?
    @ObservationIgnored var pulsacion: Pulsacion?
    /// El documento de la versión actual de la foto: el de 0.1 (exposición y contraste) o el revelado de 0.2 (I13.1).
    private(set) var documento: Documento = .proceso1(.neutro) {
        didSet {
            valores.removeAll(keepingCapacity: true)
            if let r = revelado, r.material != materialSecciones { cargarSecciones(r.material) }
            // Sólo si cambian: asignar el mismo valor también avisa a quien los lee, y cada paso de un arrastre volvía a
            // evaluar las vistas que dependen de ellos (T036).
            let asp = try? revelado?.aspecto()
            if asp != aspecto { aspecto = asp }
            let vr = info.flatMap { i in try? revelado?.vistaRecorte(ancho: i.width, alto: i.height) }
            if vr != vistaRecorte { vistaRecorte = vr }
            // El «antes» de 0.2 depende de la interpretación: si cambia mientras se enseña, se vuelve a pedir (D1).
            if mostrandoAntes, documentoAntes != antesPedido { pedirOriginal() }
            ponerAlDiaCeldas()
            if herramientaRetocar { retoquesAlDia() }
        }
    }
    /// El perfil y el tratamiento del documento de 0.2 (I13.2), como los ve el motor; `nil` con uno de 0.1.
    private(set) var aspecto: Aspecto?
    /// Dónde va el recorte del documento de 0.2 sobre la foto entera, y los tamaños de las dos vistas (I13.5, G3); `nil` con
    /// uno de 0.1.
    private(set) var vistaRecorte: VistaRecorte?
    /// Las secciones del inspector para el material del documento (vacío con un documento de 0.1).
    private(set) var secciones: [SeccionInspector] = []
    private(set) var versiones: [VersionFoto] = []
    /// El material de la interpretación que comparte cada carrete que la comparte (E4).
    var compartidas: [Int64: String] = [:]
    /// Si la versión actual de cada foto de un carrete sigue su interpretación (E4).
    var siguen: [Int64: Bool] = [:]
    /// Las secciones desplegadas del inspector; se conservan al cambiar de foto.
    var desplegadas: Set<String> = ["perfil", "luz", "color", "negativo"]
    /// Las secciones con «Más» abierto.
    var masDesplegadas: Set<String> = []
    private(set) var midiendo = false
    private(set) var editada: CGImage?
    /// El documento con que empieza la foto activa: de él sale el giro de la cámara al restablecer (T018).
    private var inicialDeLaFoto: DocumentoRevelado?
    private(set) var original: CGImage?
    private(set) var histograma: Histograma?
    private(set) var histogramaOriginal: Histograma?
    private(set) var info: InfoImagen?
    private(set) var integridad: BibliotecaMotor.Integridad?
    var miniaturas: [Int64: CGImage] = [:]
    /// El último encargo de miniatura de cada foto. Se revelan en segundo plano y en paralelo: sin esto, la de un documento de
    /// antes podía acabar después y quedarse (E6, medido el 18-dic: 4 de 10 vueltas de cambio, deshacer y rehacer seguidos).
    @ObservationIgnored private var encargoMiniatura: [Int64: Int] = [:]
    /// El «antes» y el «después» lado a lado, con la división (`Y`).
    var comparar = false { didSet { antesCambiado() } }
    /// El «antes» a pantalla completa (`\`), I13.2 D1.
    var verAntes = false { didSet { antesCambiado() } }
    var mostrandoAntes: Bool { comparar || verAntes }
    /// Lo que pinta el visor: el «antes» a pantalla completa, o el revelado (con la división encima si se compara).
    var imagenVisor: CGImage? { verAntes && !herramientaRecorte ? original : editada }
    var divisionVisible: Bool { comparar && !verAntes && !herramientaRecorte }
    /// El tamaño en píxeles de lo que enseña el visor: la foto entera con la herramienta de recorte abierta, el recorte con
    /// ella cerrada (con un recorte, el revelado mide menos que el original: I13.5, G1); en 0.1, el original.
    var pixelesVisor: CGSize? {
        guard let info else { return nil }
        guard let v = vistaRecorte else { return CGSize(width: info.width, height: info.height) }
        let t = herramientaRecorte ? v.tamano : v.recortado
        return CGSize(width: t[0], height: t[1])
    }
    /// Cuántas veces se ha pedido revelar el «antes» (para el guion: mover un control del revelado no lo vuelve a pedir).
    private(set) var pedidosAntes = 0
    /// El documento revelado como «antes» la última vez que se pidió.
    private var antesPedido: Documento?
    var division = 0.5
    var marcaRecorte = false { didSet { pedirRevelado() } }
    /// La herramienta de recorte (I13.5, G3, DT046): abierta, la vista es la foto entera sin recortar con el recorte encima.
    var herramientaRecorte = false { didSet { if herramientaRecorte != oldValue { recorteAbiertoOCerrado() } } }
    /// El juicio del negativo que se ve y su propuesta (0.6, DT086, `ModeloTecnico.swift`).
    var tecnico: JuicioDeFoto?
    /// El técnico en las fotos elegidas: por dónde va, y qué hizo la última vez.
    var tecnicoEnLote: TecnicoEnLote?
    var ultimoTecnicoEnLote: InformeTecnico?
    /// La herramienta de retocar (0.5, DT085, `ModeloRetocar.swift`): buscar motas, quitarlas con un clic o arrastrando.
    var herramientaRetocar = false { didSet { if herramientaRetocar != oldValue { retocarAbiertoOCerrado() } } }
    /// Las motas que se proponen quitar (no están en el documento) y los retoques del documento, donde se ven.
    var motas: [Mota] = []
    var retoques: [Mota] = []
    var sensibilidadMotas = 50.0 { didSet { if sensibilidadMotas != oldValue, motasBuscadas { retoquesAlDia() } } }
    /// El radio de lo que se quita a mano, en tanto por ciento del ancho de la vista.
    var tamanoRetoque = 0.5
    var motasBuscadas = false
    var buscandoMotas = false
    /// Si se ven las marcas de los retoques y de las propuestas.
    var marcasRetoque = true
    /// El trazo que se está arrastrando, de 0 a 1 en la vista.
    var trazoRetoque: [CGPoint]?
    /// Las propuestas que ya se descartaron, por sus puntos: no se vuelven a proponer.
    @ObservationIgnored var motasDescartadas: [[[Double]]] = []
    /// Los retoques que aún no han acabado, en fila: ningún clic se pierde.
    @ObservationIgnored var colaRetoque: Task<Void, Never>?
    @ObservationIgnored var tareaMotas: Task<Void, Never>?
    @ObservationIgnored var motasPendientes = false
    /// La guía de composición del recorte (un id de `GuiaRecorte`; tercios por defecto, como Lightcraft) y su orientación
    /// (0–3: refleja el triángulo y la espiral).
    var guiaRecorte = "thirds"
    var orientacionGuia = 0
    /// El gesto de recorte en curso (arrastrar un asa, mover, girar): sin observar, cambia con cada evento del ratón.
    @ObservationIgnored var gestoRecorte: GestoRecorte?
    /// El monitor de las teclas de la herramienta de recorte, mientras está abierta (`teclasRecorte`).
    @ObservationIgnored var monitorRecorte: Any?
    /// Si el gesto en curso gira (el visor dibuja entonces la rejilla de 4 × 4 de Lightcraft).
    var girandoRecorte = false
    /// Por qué el último paso de un gesto de recorte no se pudo dar (un giro que dejaría el recorte demasiado pequeño): el
    /// recorte se queda en el último que sí (como el `status` de Lightcraft).
    var avisoRecorte: String?
    /// La herramienta de enderezar (I13.5, G4, DT048): arrastrar a lo largo del horizonte endereza; doble clic, «Auto».
    var herramientaEnderezar = false
    /// La línea que se está dibujando con ella, en coordenadas del lienzo (el visor la pinta).
    var lineaEnderezar: [CGPoint]?
    /// Lo que dijo la última perspectiva automática que no pudo hacerse entera, y de qué foto (como la nota de Lightcraft).
    var notaPerspectiva: (foto: Int64, texto: String)?
    /// Mientras el motor analiza la foto para el «Auto» o la perspectiva.
    var analizandoGeometria = false
    var mostrarInspector = true
    var mostrarTira = true
    /// El aviso a la vista, en su hoja con «Vale». Uno cada vez (T024): uno que llega con otro abierto espera en la cola y
    /// sale tras el «Vale» del anterior; un texto igual al de la vista o al último de la cola no se encola. Antes la hoja
    /// seguía enseñando el primero y «Vale» borraba el segundo sin enseñarlo. Poner `nil` cierra el de la vista (es lo que
    /// hace la hoja al cerrarse; quitarlo por código con la hoja abierta tumbaba la app, T024).
    var aviso: String? {
        get { avisoVisible?.texto }
        set {
            guard let t = newValue else {
                if let v = avisoVisible { cerrarAviso(v.id) }
                return
            }
            if avisoVisible == nil, colaAvisos.isEmpty {
                numeroAviso += 1
                avisoVisible = (numeroAviso, t)
            } else if avisoVisible?.texto != t, colaAvisos.last != t {
                colaAvisos.append(t)
            }
        }
    }
    private(set) var avisoVisible: (id: Int, texto: String)?
    private var colaAvisos: [String] = []
    private var numeroAviso = 0

    /// Cierra el aviso `id` si es el de la vista (la hoja avisa dos veces: el botón y el cierre) y, si hay otro en la cola,
    /// lo enseña cuando la hoja ya se fue: abrir otra con la anterior cerrándose es el camino que tumbaba la app (T024).
    func cerrarAviso(_ id: Int) {
        guard avisoVisible?.id == id else { return }
        avisoVisible = nil
        guard !colaAvisos.isEmpty else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(350))
            guard avisoVisible == nil, !colaAvisos.isEmpty else { return }
            numeroAviso += 1
            avisoVisible = (numeroAviso, colaAvisos.removeFirst())
        }
    }
    private(set) var ultimaExportacion: InformeExportacion?
    private(set) var cargando = false
    /// Petición de zoom al visor: cambia el número para que el visor la aplique una vez.
    private(set) var peticionZoom: (Zoom, Int) = (.ajustar, 0)
    private(set) var aumento: CGFloat = 1
    /// El lienzo del visor en píxeles físicos (T038), o `nil` sin visor. Sin observar: lo pone el visor al maquetarse.
    @ObservationIgnored private(set) var lienzoVisor: CGSize?
    /// Latencia de la última vuelta deslizador → imagen nueva (motor + creación del CGImage + vuelta al principal).
    private(set) var ultimaLatencia: Double?
    /// Los revelados del proceso 2 que llevaba la sesión al acabar la última vista (I13.6, T036; lo lee el guion).
    @ObservationIgnored private(set) var ultimosRevelados: Int?
    private(set) var ultimoMotor: Double?
    /// Por dónde salió la última vista: «GPU», o «CPU» con el motivo si se pidió a la GPU y no pudo (I13.6, F2).
    private(set) var ultimaVistaPor: String?
    /// Lo que la última vista esperó antes del motor (de la petición a que empieza) y después (de que acaba a que llega al
    /// modelo), en segundos (I13.6: el sobrecoste de la app sobre el motor).
    private(set) var ultimaEspera: (antes: Double, despues: Double, llegada: Double)?
    /// Las etapas de la última vista en el motor (T036), para el guion.
    @ObservationIgnored private(set) var ultimasEtapas: TiemposVista?
    /// La escala de la última vista pedida: 1, o 0,6 si fue un borrador pequeño de un arrastre (I13.6, F4).
    private(set) var ultimaEscala: Float = 1
    /// El lado mayor (px) de la última vista pedida (T038: el de un borrador de arrastre, frente al de reposo).
    private(set) var ultimoLado = 0
    /// El tamaño de los borradores de un arrastre de deslizador (I13.6, F4): `DragScale` de Lightcraft, en el motor. Va a
    /// tamaño completo mientras la GPU dibuje la vista y el control no se sepa lento en esa foto; si sus borradores pasan de
    /// largo el presupuesto, baja a 0,6 hasta soltar.
    @ObservationIgnored private let escalaArrastre = EscalaArrastre()
    /// El control que se arrastra, o nil.
    @ObservationIgnored private var arrastre: String?
    /// Cuenta las vistas que llegan: la clave de la que está en pantalla.
    @ObservationIgnored private var claveVista: UInt64 = 0
    /// Si la última vista la dibujó la GPU.
    @ObservationIgnored private var vistaPorGPU = false
    var undoManager: UndoManager?

    private(set) var biblioteca: BibliotecaMotor?
    private(set) var revelador: Revelador?
    /// La sesión del motor de la foto que se ve (para los análisis de otras extensiones: la geometría, G4).
    var sesionMotor: SesionMotor? { revelador?.sesion }
    private var reveladorOriginal: Revelador?
    private var ladoActual = 0
    private var portapapeles: Documento?
    /// Los grupos de lo copiado en 0.2 (en el orden de la lista); en 0.1 no hay grupos y se pega entero.
    private(set) var gruposCopiados: [String]?
    /// La hoja «Copiar ajustes» de 0.2 (I13.2, D3): qué grupos se copian. La elección se recuerda entre copias, como en
    /// Lightroom; la primera vez, los de por defecto de Lightcraft.
    var eligiendoGrupos = false
    /// La hoja de grupos está en modo «Sincronizar» (I13.3, E3): de la activa a las elegidas.
    var sincronizando = false
    /// Lo que hizo la última sincronización (para el guion y para el aviso).
    var ultimaSincronizacion: InformeSincronizacion?
    /// El destino del deshacer de lo que toca varias fotos (DT034): no se vacía al cambiar de foto.
    @ObservationIgnored let deshacerBiblioteca = DeshacerBiblioteca()
    var gruposElegidos = Set(Modelo.grupos.filter(\.porDefecto).map(\.id))
    /// Los grupos del motor (los de Lightcraft, en español). Vacía sólo si el motor no la da: entonces copiar lo dice.
    static let grupos: [GrupoAjustes] = (try? GrupoAjustes.lista()) ?? []
    /// Los presets de fábrica de Lightcraft (I13.2, D4), en español. `nil` sólo si el motor no da la lista: no se enseñan.
    static let presets: Presets? = try? Presets.lista()
    /// Las recetas de cámara (T050) y la que se está mirando en su apartado: su ficha se queda a la vista al cambiar de foto.
    static let recetasCamara: [RecetaCamara] = (try? RecetaCamara.lista()) ?? []
    var recetaCamara: RecetaCamara?
    /// Los presets de Lightroom y Camera Raw importados (T047), por grupo y nombre: los ficheros de su carpeta.
    var presetsImportados: [PresetLightroom] = []
    /// Los tonos de la conversión del negativo (I13.2, D7, DT033), con su nombre en español.
    static let tonos: [TonoNegativo] = (try? TonoNegativo.lista()) ?? []
    /// El cuentagotas de la base está esperando un clic en el visor (D7). Se apaga al elegir o al cambiar de foto.
    var cuentagotasBase = false
    /// El del punto gris de un negativo color (B1), igual. Nunca los dos a la vez.
    var cuentagotasGris = false
    /// Las listas de la conversión del negativo color (B1: presets de película, aspectos y balances), en español.
    static let listasColor: ListasNegativoColor? = try? ListasNegativoColor.delMotor()
    /// El último preset aplicado (I13.2, D4, DT032). Su cantidad se compone sobre `antes`, el documento de antes del
    /// preset, y sólo se ofrece mientras el documento de la foto es el que dejó (`presetVigente`), como en Lightcraft.
    private(set) var presetAplicado: PresetAplicado?
    @ObservationIgnored private var valores: [String: Double] = [:]
    @ObservationIgnored private var materialSecciones: String?
    @ObservationIgnored private var seccionesPorMaterial: [String: [SeccionInspector]] = [:]
    private var tareaRevelado: Task<Void, Never>?
    private var tareaHistograma: Task<Void, Never>?
    /// T038: el modelo de ruido del primer borrador de un arrastre, calculado tras cada vista en reposo.
    private var tareaPrecalentado: Task<Void, Never>?
    /// T038: cuántas veces el precalentado calculó algo (lo lee el guion; 0 si nunca hizo falta o la GPU está apagada).
    @ObservationIgnored private(set) var precalentados = 0
    static let ladoVista = 2560
    /// La vista por la GPU de Lightcraft (I13.6, F2, DT051); `CEDAR_GPU=0` la apaga (para comparar, o en una máquina donde
    /// falle).
    static let gpu = ProcessInfo.processInfo.environment["CEDAR_GPU"] != "0"

    init() {
        do {
            biblioteca = try BibliotecaMotor.porDefecto()
            fotos = try biblioteca?.fotos() ?? []
            carretes = try biblioteca?.carretes() ?? []
        } catch { aviso = "No se pudo abrir la biblioteca: \(error)" }
    }

    /// Biblioteca aparte (el guion de verificación no toca la de la persona).
    init(rutaBiblioteca: String) {
        do {
            biblioteca = try BibliotecaMotor(ruta: rutaBiblioteca)
            fotos = try biblioteca?.fotos() ?? []
            carretes = try biblioteca?.carretes() ?? []
        } catch { aviso = "No se pudo abrir la biblioteca: \(error)" }
    }

    var fotoSeleccionada: Foto? { fotos.first { $0.id == seleccion } }
    var hayFoto: Bool { revelador != nil }
    /// El documento de 0.1, si la versión actual lo es.
    var edicion: DocumentoEdicion? { if case let .proceso1(d) = documento { d } else { nil } }
    /// El revelado de 0.2, si la versión actual lo es.
    var revelado: DocumentoRevelado? { if case let .proceso2(d) = documento { d } else { nil } }

    /// El documento con que se abre una foto: el de su versión actual o, si no tiene, el inicial de 0.2 (con la
    /// interpretación de su carrete si la comparte). Un error al leerlo se dice: tomarlo por «sin editar» guardaría un
    /// documento nuevo encima del que no se pudo leer.
    func documentoDe(_ id: Int64) throws -> Documento {
        guard let b = biblioteca else { throw CedarError(codigo: 99, mensaje: "sin biblioteca") }
        if let d = try b.documento(foto: id) { return d }
        return .proceso2(try b.documentoInicial(foto: id))
    }

    private func cargarSecciones(_ material: String) {
        materialSecciones = material
        if let s = seccionesPorMaterial[material] { secciones = s; return }
        do {
            let s = try SeccionInspector.de(material: material)
            seccionesPorMaterial[material] = s
            secciones = s
        } catch {
            secciones = []
            aviso = "El inspector de «\(material)» no se pudo construir: \(error)"
        }
    }

    // MARK: Biblioteca

    func importar(_ urls: [URL]) async {
        var ultima: Foto?
        for url in urls {
            do {
                let s = try await Revelador.abrir(url.path)
                guard let biblioteca else { break }
                let f = try biblioteca.anadir(s)
                if !fotos.contains(where: { $0.id == f.id }) { fotos.append(f) }
                ultima = f
                miniatura(de: f, sesion: s)
            } catch { aviso = "\(url.lastPathComponent): \(error)" }
        }
        if let ultima { await seleccionar(ultima.id) }
    }

    func dialogoImportar() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.canChooseDirectories = false
        p.allowedContentTypes = [.tiff, .jpeg, .png]
        p.message = "TIFF (8 o 16 bits), JPEG o PNG. Los originales no se copian ni se modifican."
        guard p.runModal() == .OK else { return }
        let urls = p.urls
        Task { await importar(urls) }
    }

    func seleccionar(_ id: Foto.ID?) async {
        guard let id, let f = fotos.first(where: { $0.id == id }) else { return }
        elegirControl(nil)
        if !elegidas.contains(id) { elegidas = [id] }
        seleccion = id
        cuentagotasBase = false
        cuentagotasGris = false
        herramientaRecorte = false
        herramientaRetocar = false
        tecnico = nil
        gestoRecorte = nil
        cargando = true
        defer { cargando = false }
        editada = nil
        olvidarAntes()
        histograma = nil
        ultimaExportacion = nil
        revelador = nil
        reveladorOriginal = nil
        integridad = try? biblioteca?.comprobar(foto: f.id)
        do {
            let s = try await Revelador.abrir(f.path)
            guard seleccion == id else { return }
            s.usarGPU(Modelo.gpu)
            info = s.info
            let doc: Documento
            do { doc = try documentoDe(f.id) } catch {
                info = nil
                aviso = "No se pudo leer el revelado de \(f.nombre): \(error)"
                return
            }
            revelador = Revelador(sesion: s)
            reveladorOriginal = Revelador(sesion: s)
            inicialDeLaFoto = try? biblioteca?.documentoInicial(foto: f.id)
            documento = doc
            versiones = (try? biblioteca?.versiones(foto: f.id)) ?? []
            undoManager?.removeAllActions(withTarget: self)
            ladoActual = min(Modelo.ladoVista, max(s.info.width, s.info.height))
            peticionZoom = (.ajustar, peticionZoom.1 + 1)
            pedirRevelado()
            if mostrandoAntes { pedirOriginal() }
        } catch {
            info = nil
            aviso = integridad == .noEsta ? "El original ya no está en \(f.path)." : "\(error)"
        }
    }

    /// Vuelve a leer de la biblioteca el documento de la foto activa, cuando algo lo cambió fuera de su deshacer (deshacer
    /// una sincronización, E3).
    func releerDocumento() {
        guard let id = seleccion, let d = try? documentoDe(id), d != documento else { return }
        documento = d
        // Lo deshecho de esta foto partía del documento de antes: deshacerlo guardaría aquél (DT008).
        undoManager?.removeAllActions(withTarget: self)
        pedirRevelado()
    }

    /// Si la versión actual sigue la interpretación de su carrete y el documento trae otra, la versión pasa antes a excepción
    /// (E4, DT035): el motor no guarda en una que sigue al carrete una interpretación distinta (DT023), y cambiarla para todo
    /// el carrete tocaría otras fotos sin pedirlo. Se dice, y «Seguir al carrete» lo devuelve.
    private func separarDelCarreteSiCambia() throws {
        guard let b = biblioteca, let v = versiones.first(where: \.current), v.follows_roll,
              let c = fotoSeleccionada?.roll_id, case let .proceso2(r) = documento else { return }
        let json = { (s: String?) -> NSDictionary? in
            s.flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? NSDictionary }
        }
        let propia = json(r.json())?["interpretation"] as? NSDictionary
        guard propia != json(try b.interpretacionCompartida(carrete: c)) else { return }
        try b.seguirCarrete(version: v.id, false)
        releerVersiones()
        siguen[v.frame_id] = false
        let nombre = carretes.first { $0.id == c }?.name ?? "su carrete"
        aviso = "Esta foto seguía la interpretación del carrete «\(nombre)»; con este cambio es una excepción y tiene la suya. "
            + "Para cambiarla en todo el carrete, «Compartir la de esta foto»; para volver a la del carrete, «Seguir al carrete»."
    }

    /// Vuelve a leer las versiones de la foto activa (seguir al carrete cambia la suya, E4).
    func releerVersiones() {
        guard let id = seleccion, let b = biblioteca else { return }
        versiones = (try? b.versiones(foto: id)) ?? versiones
    }

    /// Hay una hoja, una confirmación o un aviso delante: los atajos sin modificador del visor (`\`, `y`, `j`, ← y →) no
    /// actúan, para que teclear en un campo de la hoja no cambie lo de detrás (T019; medido el 18-dic: ← y → seguidos en el
    /// nombre de una receta de exportación pasaban, medio segundo después, a la foto siguiente).
    var hojaDelante: Bool {
        hojaNumero != nil || hojaVersion != nil || hojaExportar != nil || hojaRecetas != nil || eligiendoGrupos || hojaCarrete != nil || aviso != nil
            || versionABorrar != nil || carreteABorrar != nil
    }

    /// Al abrir o cerrar la herramienta de recorte la vista cambia (la foto entera o el recorte): se suelta el gesto, se
    /// reencaja y se vuelve a revelar.
    func recorteAbiertoOCerrado() {
        gestoRecorte = nil
        girandoRecorte = false
        avisoRecorte = nil
        herramientaEnderezar = false
        lineaEnderezar = nil
        if herramientaRecorte { (cuentagotasBase, cuentagotasGris, herramientaRetocar) = (false, false, false) }
        teclasRecorte(herramientaRecorte)
        zoom(.ajustar)
        pedirRevelado()
    }

    /// SwiftUI sólo pone al día las opciones de un menú cuando se abre: si «Foto» o «Vista» se miraron con una hoja delante,
    /// sus atajos (← y →, `\`, `y`, `j`, `r`) se quedaban desactivados al cerrarla hasta volver a abrir ese menú (22-dic). Se
    /// piden de nuevo, en la vuelta siguiente: en ésta SwiftUI aún tiene lo de antes.
    static func ponerMenusAlDia() { DispatchQueue.main.async { menusAlDia() } }

    static func menusAlDia() {
        for i in NSApp.mainMenu?.items ?? [] { if let s = i.submenu { s.delegate?.menuNeedsUpdate?(s) } }
    }

    /// Lo mismo pasa con todo lo que activa una opción: mirar «Vista» sin foto y abrir una dejaba muertas R, Q, J e Y (23-dic).
    /// Cada tecla encuentra los menús al día, sin tener que acordarse de qué los cambia.
    func vigilarTeclas() {
        guard monitorTeclas == nil else { return }
        monitorTeclas = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { e in
            if !e.isARepeat { MainActor.assumeIsolated { Modelo.menusAlDia() } }
            return e
        }
    }

    /// Un atajo sin modificador del visor: no hace nada con una hoja delante. La guarda va en la acción y no sólo en el menú
    /// porque la acción de un atajo puede llegar después de la pulsación (lo medido de `hojaDelante`).
    func atajoDelVisor(_ accion: () -> Void) {
        if !hojaDelante { accion() }
    }

    /// La anterior o la siguiente, en el orden de Studio (el de la tira).
    func moverSeleccion(_ paso: Int) {
        let orden = ordenStudio
        guard !orden.isEmpty else { return }
        let i = orden.firstIndex { $0.id == seleccion } ?? -paso
        let j = min(max(i + paso, 0), orden.count - 1)
        if orden[j].id != seleccion { Task { await seleccionar(orden[j].id) } }
    }

    private func encargarMiniatura(_ id: Int64) -> Int {
        let n = (encargoMiniatura[id] ?? 0) + 1
        encargoMiniatura[id] = n
        return n
    }

    /// Una miniatura que llega: entra sólo si es la del último encargo de esa foto.
    private func recibirMiniatura(_ img: CGImage, foto id: Int64, encargo n: Int) {
        if encargoMiniatura[id] == n { miniaturas[id] = img }
    }

    func miniatura(de f: Foto, sesion: SesionMotor) {
        guard let doc = try? documentoDe(f.id) else { return }
        let n = encargarMiniatura(f.id)
        Task.detached(priority: .utility) {
            let img = try? sesion.revelar(doc, ladoMayor: 320)
            await MainActor.run { if let img { self.recibirMiniatura(img, foto: f.id, encargo: n) } }
        }
    }

    func cargarMiniaturas() {
        for f in fotos where miniaturas[f.id] == nil {
            let ruta = f.path
            guard let doc = try? documentoDe(f.id) else { continue }
            let n = encargarMiniatura(f.id)
            Task.detached(priority: .utility) {
                guard let s = try? SesionMotor(ruta: ruta), let img = try? s.revelar(doc, ladoMayor: 320) else { return }
                await MainActor.run { self.recibirMiniatura(img, foto: f.id, encargo: n) }
            }
        }
    }

    // MARK: Edición (con deshacer, DT008)

    /// Cambia el documento sin registrar deshacer: lo que pasa mientras se arrastra un deslizador.
    func previsualizar(_ doc: Documento) {
        documento = doc
        pedirRevelado()
    }

    func previsualizar(_ doc: DocumentoEdicion) { previsualizar(.proceso1(doc)) }

    /// Fija el documento como un paso de deshacer y lo guarda en la biblioteca. Si la biblioteca no lo acepta (una versión
    /// que sigue la interpretación de su carrete, por ejemplo), vuelve al anterior y lo dice: lo que se ve es lo guardado.
    func confirmar(_ nuevo: Documento, desde anterior: Documento, nombre: String) {
        documento = nuevo
        let eraBorrador = acabarArrastre()
        // Al soltar en el valor de partida no hay paso que guardar, pero la vista puede ser un borrador pequeño.
        guard nuevo != anterior else {
            if eraBorrador { pedirRevelado() }
            return
        }
        guard guardar() else {
            documento = anterior
            pedirRevelado()
            return
        }
        undoManager?.registerUndo(withTarget: self) { m in
            MainActor.assumeIsolated { m.confirmar(anterior, desde: nuevo, nombre: nombre) }
        }
        undoManager?.setActionName(nombre)
        pedirRevelado()
    }

    func confirmar(_ nuevo: DocumentoEdicion, desde anterior: DocumentoEdicion, nombre: String) {
        confirmar(.proceso1(nuevo), desde: .proceso1(anterior), nombre: nombre)
    }

    /// El revelado por defecto de la foto activa: conserva la interpretación (material, medida, modo, perfil) y el giro es el
    /// de la cámara (T018), no el de los píxeles guardados: si no, una vertical se quedaría tumbada.
    private func porDefecto(_ d: DocumentoRevelado) throws -> DocumentoRevelado {
        let limpio = try d.sinRevelado()
        return try inicialDeLaFoto.map { try limpio.conGeometria(de: $0) } ?? limpio
    }

    /// Restablecer deja el revelado por defecto (`porDefecto`).
    func restablecer() {
        do {
            switch documento {
            case .proceso1: confirmar(.proceso1(.neutro), desde: documento, nombre: "Restablecer")
            case let .proceso2(d): confirmar(.proceso2(try porDefecto(d)), desde: documento, nombre: "Restablecer")
            }
        } catch { aviso = "No se pudo restablecer: \(error)" }
    }

    /// Si no hay nada que restablecer.
    var restablecido: Bool {
        switch documento {
        case let .proceso1(d): d.esNeutro
        case let .proceso2(d): (try? porDefecto(d)) == d
        }
    }

    /// Copiar ajustes: en 0.1, el documento entero (sólo tiene exposición y contraste); en 0.2, abre la hoja para elegir
    /// los grupos, como «Copiar ajustes…» de Lightroom (I13.2, D3).
    func copiarAjustes() {
        switch documento {
        case .proceso1:
            portapapeles = documento
            gruposCopiados = nil
        case .proceso2:
            guard !Modelo.grupos.isEmpty else {
                aviso = "El motor no dio la lista de grupos de ajustes: no se puede copiar por grupos."
                return
            }
            eligiendoGrupos = true
        }
    }

    /// La hoja confirmada: copia el documento con los grupos marcados.
    func copiarGrupos() {
        portapapeles = documento
        gruposCopiados = Modelo.grupos.map(\.id).filter(gruposElegidos.contains)
        eligiendoGrupos = false
    }

    var puedePegar: Bool { portapapeles != nil && hayFoto }

    /// Pega lo copiado en un paso de deshacer: en 0.1, el documento entero; en 0.2, sólo los grupos copiados (lo demás de
    /// la foto se queda), y si la conversión del negativo no viaja (materiales distintos), se dice. Entre un documento de
    /// 0.1 y uno de 0.2 no se puede (son procesos distintos): se dice, y antes hay que pasar la foto al revelado de 0.2.
    func pegarAjustes() {
        guard let p = portapapeles else { return }
        switch (p, documento) {
        case (.proceso1, .proceso1): confirmar(p, desde: documento, nombre: "Pegar ajustes")
        case let (.proceso2(origen), .proceso2(destino)):
            do {
                let r = try destino.pegando(origen, grupos: gruposCopiados ?? [])
                confirmar(.proceso2(r.documento), desde: documento, nombre: "Pegar ajustes")
                if r.conversionSinPegar {
                    aviso = "La conversión del negativo no se pegó (lo copiado es de \(Modelo.conArticulo(origen.material)) y esta "
                        + "foto, de \(Modelo.conArticulo(destino.material))): sólo se pega entre fotos del mismo material. Lo demás, sí."
                }
            } catch { aviso = "No se pudo pegar: \(error)" }
        default:
            aviso = "Lo copiado es de \(p.etiqueta) y esta foto está en \(documento.etiqueta): no se pega entre procesos distintos."
        }
    }

    /// El material dentro de una frase: «un negativo B/N».
    static func conArticulo(_ material: String) -> String {
        switch material {
        case "digital": "un digital"
        case "negative_bw": "un negativo B/N"
        case "negative_colour": "un negativo color"
        case "positive_colour": "una diapositiva"
        default: material
        }
    }

    @discardableResult
    private func guardar() -> Bool {
        guard let id = seleccion else { return false }
        do {
            try separarDelCarreteSiCambia()
            try biblioteca?.guardar(documento, foto: id)
            if let i = fotos.firstIndex(where: { $0.id == id }), !fotos[i].has_edit, let nuevas = try biblioteca?.fotos() {
                fotos = nuevas
            }
            if versiones.isEmpty { versiones = (try? biblioteca?.versiones(foto: id)) ?? [] }
        } catch {
            aviso = "No se guardó: \(error)"
            return false
        }
        if let f = fotoSeleccionada, let s = revelador?.sesion { miniatura(de: f, sesion: s) }
        return true
    }

    // MARK: El revelado de 0.2 (I13.1)

    /// El valor de un control en el documento (en sus unidades), con caché hasta el próximo cambio del documento.
    func valorDocumento(_ id: String) -> Double? {
        if let v = valores[id] { return v }
        guard let r = revelado, let v = try? r.valor(id) else { return nil }
        valores[id] = v
        return v
    }

    /// La celda del deslizador de un control (B4); se crea con el documento la primera vez que se pide.
    func celda(_ c: ControlInspector) -> CeldaControl {
        if let x = celdas[c.id] { return x }
        let x = CeldaControl(valor: enseñado(c), activo: activo(c))
        celdas[c.id] = x
        return x
    }

    /// Pone las celdas al día con el documento (B4): una sola lectura del documento para todos los controles del
    /// inspector, y cada celda cambia (y avisa a su deslizador) sólo si cambia lo que enseña. Las de controles que el
    /// inspector no tiene ahora no se tocan: no se ven, y al volver su material el documento cambia y se ponen al día.
    private func ponerAlDiaCeldas() {
        guard !celdas.isEmpty, let r = revelado else { return }
        let controles = secciones.flatMap(\.controles)
        if let (docs, ens) = try? r.valores(controles.map(\.id)) {
            for (i, c) in controles.enumerated() { valores[c.id] = docs[i] }
            for (i, c) in controles.enumerated() {
                guard let x = celdas[c.id] else { continue }
                let v = c.escala == "directa" ? docs[i] : ens[i]
                if x.valor != v { x.valor = v }
                let a = activo(c)
                if x.activo != a { x.activo = a }
            }
        } else {
            // No debería pasar (son los controles del inspector): uno a uno, que es lo mismo.
            for c in controles {
                guard let x = celdas[c.id] else { continue }
                let v = enseñado(c), a = activo(c)
                if x.valor != v { x.valor = v }
                if x.activo != a { x.activo = a }
            }
        }
    }

    /// B4, para el guion: las celdas del inspector que no enseñan lo del documento, leído control a control por la frontera
    /// (sin la caché ni la lectura conjunta con que se ponen al día).
    func celdasDesalineadas() -> (celdas: Int, distintas: [String]) {
        let porId = Dictionary(secciones.flatMap(\.controles).map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        var n = 0
        var malas: [String] = []
        for (id, x) in celdas {
            guard let c = porId[id] else { continue }
            n += 1
            var v = c.defecto
            if let r = revelado, let d = try? r.valor(id) { v = c.escala == "directa" ? d : ((try? c.enseñado(d)) ?? c.defecto) }
            let a = activo(c)
            if abs(x.valor - v) > 1e-9 || x.activo != a { malas.append("\(c.nombre) (\(id)): \(x.valor)/\(x.activo), y el documento \(v)/\(a)") }
        }
        return (n, malas.sorted())
    }

    /// Si un control ya tiene celda (su deslizador se ha evaluado alguna vez).
    func tieneCelda(_ id: String) -> Bool { celdas[id] != nil }

    /// Lo que enseña el deslizador de un control.
    func enseñado(_ c: ControlInspector) -> Double {
        guard let v = valorDocumento(c.id) else { return c.defecto }
        if c.escala == "directa" { return v }
        return (try? c.enseñado(v)) ?? c.defecto
    }

    /// Si el control actúa ya: su dependencia (otro control fuera de su valor por defecto, o el modo avanzado) se cumple.
    func activo(_ c: ControlInspector) -> Bool {
        if c.soloColor != nil, let a = aspecto, a.bn, a.mezclaBnNeutra { return false }
        guard let dep = c.depende else { return true }
        if dep.avanzado == true { return revelado?.avanzado ?? false }
        if dep.perfil == true {
            let defecto = secciones.lazy.compactMap(\.perfiles).first?.first?.id
            return aspecto.map { $0.perfil != defecto } ?? false
        }
        if dep.bn == true { return aspecto?.bn ?? false }
        guard let otro = dep.control else { return true }
        let def = secciones.lazy.flatMap(\.controles).first { $0.id == otro }?.defecto
        guard let v = valorDocumento(otro), let def else { return true }
        return abs(v - def) > 1e-9
    }

    /// Por qué un control no actúa ahora: «sólo en color» en blanco y negro, o su dependencia.
    func motivo(_ c: ControlInspector) -> String {
        if let s = c.soloColor, let a = aspecto, a.bn, a.mezclaBnNeutra { return s }
        return c.depende?.motivo ?? ""
    }

    /// Mientras se arrastra: el documento cambia y se revela, sin deshacer ni guardar.
    func previsualizar(_ c: ControlInspector, enseñado v: Double) {
        guard let r = revelado else { return }
        arrastre = c.id
        do { previsualizar(.proceso2(try fijando(r, c, try c.delDocumento(v)))) } catch { aviso = "\(c.nombre): \(error)" }
    }

    /// El arrastre acabó (se soltó el deslizador, o el guion pasa a otro control): `EscalaArrastre` pone al día lo que sabe
    /// del control. Dice si la última vista era un borrador pequeño, que hay que volver a pedir a tamaño completo.
    @discardableResult
    func acabarArrastre() -> Bool {
        guard arrastre != nil else { return false }
        arrastre = nil
        _ = escalaArrastre.escala(foto: seleccion ?? 0, control: nil, gpu: vistaPorGPU, visto: nil, ahora: Modelo.reloj())
        return ultimaEscala < 1
    }

    /// Segundos de un reloj que no salta (el de `EscalaArrastre`).
    private static func reloj() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e9 }

    /// Al soltar: un paso de deshacer con el nombre del control, y se guarda.
    func confirmar(_ c: ControlInspector, desde anterior: Documento) {
        // Los de las secciones que deforman la foto: el valor final, fijado de una vez sobre el documento de antes del
        // arrastre, como `end_interaction` de Lightcraft. Con «Restringir», cada vista previa reencaja el recorte desde la
        // anterior, y la cadena no da el mismo recorte que reencajarlo una vez desde el de partida (T034).
        if controlesPorElRecorte.contains(c.id), case .proceso2(let a) = anterior, let v = valorDocumento(c.id) {
            do { confirmar(.proceso2(try fijando(a, c, v)), desde: anterior, nombre: c.nombre) } catch {
                aviso = "\(c.nombre): \(error)"
                documento = anterior
                acabarArrastre()
                pedirRevelado()
            }
            return
        }
        confirmar(documento, desde: anterior, nombre: c.nombre)
    }

    /// Doble clic: el control a su valor por defecto, en un paso de deshacer.
    func restablecer(_ c: ControlInspector) {
        guard let r = revelado else { return }
        do {
            let d = try fijando(r, c, try c.delDocumento(c.defecto))
            confirmar(.proceso2(d), desde: documento, nombre: c.nombre)
        } catch { aviso = "\(c.nombre): \(error)" }
    }

    /// El material de la foto. Un negativo o una diapositiva se miden al elegirlos (base y puntos tonales, o el velo de la
    /// montura), en el mismo paso de deshacer.
    func cambiarMaterial(_ material: String) {
        guard let r = revelado, r.material != material else { return }
        do {
            let d = try r.conMaterial(material)
            if material == "digital" { confirmar(.proceso2(d), desde: documento, nombre: "Material") } else { medir(d, nombre: "Material") }
        } catch { aviso = "Material: \(error)" }
    }

    /// Vuelve a medir el negativo o la diapositiva.
    func volverAMedir() {
        guard let r = revelado else { return }
        medir(r, nombre: "Medir")
    }

    private func medir(_ d: DocumentoRevelado, nombre: String) {
        guard let s = revelador?.sesion, let id = seleccion else { return }
        let anterior = documento
        midiendo = true
        Task {
            defer { midiendo = false }
            do {
                let medido = try await Task.detached(priority: .userInitiated) {
                    d.material == "positive_colour" ? try s.medirVelo(d) : try s.medirNegativo(d)
                }.value
                guard seleccion == id, documento == anterior else { return }
                confirmar(.proceso2(medido), desde: anterior, nombre: nombre)
            } catch { aviso = "No se pudo medir: \(error)" }
        }
    }

    // MARK: Negativo avanzado (I13.2, D7, DT033)

    /// Elige el tono de la conversión: un paso de deshacer.
    func cambiarTono(_ id: String) {
        guard let r = revelado, r.eleccionesNegativo?.tono != id else { return }
        let nombre = Modelo.tonos.first { $0.id == id }?.nombre ?? id
        do { confirmar(.proceso2(try r.conTono(id)), desde: documento, nombre: "Tono: \(nombre)") } catch { aviso = "\(error)" }
    }

    /// El clic del cuentagotas en el visor, en (`x`, `y`) de 0 a 1 sobre la imagen: su color en el escaneo es la base de la
    /// película. Un paso de deshacer; si mientras tanto cambió la foto o el documento, no se aplica.
    func elegirBase(x: Double, y: Double) {
        cuentagotasBase = false
        guard let r = revelado, let s = revelador?.sesion, let id = seleccion else { return }
        let anterior = documento
        Task {
            do {
                let d = try await Task.detached(priority: .userInitiated) { try s.elegirBase(r, x: x, y: y) }.value
                guard seleccion == id, documento == anterior else { return }
                confirmar(.proceso2(d), desde: anterior, nombre: "Base de la película")
            } catch { aviso = "No se pudo elegir la base: \(error)" }
        }
    }

    /// El clic del cuentagotas en el visor: la base de la película o el punto gris, el que esté esperando.
    func elegirConCuentagotas(x: Double, y: Double) {
        if cuentagotasGris { elegirGris(x: x, y: y) } else { elegirBase(x: x, y: y) }
    }

    /// El clic del cuentagotas del gris (B1): su color en el escaneo es lo que debe salir gris. Un paso de deshacer; si
    /// mientras tanto cambió la foto o el documento, no se aplica.
    func elegirGris(x: Double, y: Double) {
        cuentagotasGris = false
        guard let r = revelado, let s = revelador?.sesion, let id = seleccion else { return }
        let anterior = documento
        Task {
            do {
                let d = try await Task.detached(priority: .userInitiated) { try s.elegirGris(r, x: x, y: y) }.value
                guard seleccion == id, documento == anterior else { return }
                confirmar(.proceso2(d), desde: anterior, nombre: "Punto gris")
            } catch { aviso = "No se pudo elegir el punto gris: \(error)" }
        }
    }

    /// Quita el punto gris elegido: vuelve al equilibrio de la medida. Un paso de deshacer.
    func quitarGris() {
        guard let r = revelado, r.eleccionesNegativo?.gris != nil else { return }
        do { confirmar(.proceso2(try r.sinGrisElegido()), desde: documento, nombre: "Quitar el punto gris") } catch { aviso = "\(error)" }
    }

    /// Una elección de la conversión del negativo color (B1): `preset` (la película), `look` (el aspecto) o `wb` (el
    /// balance). Un paso de deshacer.
    func cambiarEleccionColor(_ clave: String, _ id: String) {
        guard let r = revelado, let e = r.eleccionesNegativo, let l = Modelo.listasColor else { return }
        let (actual, lista, titulo) = switch clave {
        case "preset": (e.preset, l.presets, "Película")
        case "look": (e.aspecto, l.aspectos, "Aspecto")
        default: (e.balance, l.balances, "Balance")
        }
        guard actual != id else { return }
        let nombre = lista.first { $0.id == id }?.nombre ?? id
        do {
            confirmar(.proceso2(try r.conEleccionNegativo(clave, id)), desde: documento, nombre: "\(titulo): \(nombre)")
        } catch { aviso = "\(error)" }
    }

    /// «Medir» de un negativo color (B1): neutro o con el color de la escena. Cambiarlo vuelve a medir el escaneo, como en
    /// Lightcraft: un paso de deshacer.
    func cambiarMedida(neutra: Bool) {
        guard let r = revelado, let n = r.eleccionesNegativo?.neutro, n != neutra, let s = revelador?.sesion,
              let id = seleccion else { return }
        let anterior = documento
        midiendo = true
        Task {
            defer { midiendo = false }
            do {
                let d = try await Task.detached(priority: .userInitiated) { try s.conMedida(neutra: neutra, r) }.value
                guard seleccion == id, documento == anterior else { return }
                confirmar(.proceso2(d), desde: anterior, nombre: neutra ? "Medir: neutro" : "Medir: color de la escena")
            } catch { aviso = "No se pudo medir: \(error)" }
        }
    }

    /// Quita la base elegida: la conversión vuelve a la medida. Un paso de deshacer.
    func quitarBase() {
        guard let r = revelado, r.eleccionesNegativo?.base != nil else { return }
        do { confirmar(.proceso2(try r.sinBaseElegida()), desde: documento, nombre: "Quitar la base elegida") } catch { aviso = "\(error)" }
    }

    // MARK: Presets de fábrica (I13.2, D4, DT032)

    /// Aplica un preset de fábrica al 100 % en un paso de deshacer, compuesto sobre el revelado de la foto.
    func aplicarPreset(_ id: String) {
        guard let r = revelado, let s = seleccion, let p = Modelo.presets?.presets.first(where: { $0.id == id }) else { return }
        do {
            let d = Documento.proceso2(try r.conPreset(id, cantidad: 100))
            confirmar(d, desde: documento, nombre: "Preset: \(p.nombre)")
            // Si la biblioteca no lo aceptó, `confirmar` volvió al anterior y lo dijo: no hay cantidad que ofrecer.
            presetAplicado = documento == d ? PresetAplicado(id: id, nombre: p.nombre, foto: s, cantidad: 100, antes: r, despues: d) : nil
        } catch { aviso = "Preset «\(p.nombre)»: \(error)" }
    }

    /// Ofrece la cantidad de lo que se acaba de aplicar (un preset o una receta propia), o deja de ofrecerla con `nil`.
    func ofrecerCantidad(_ p: PresetAplicado?) { presetAplicado = p }

    /// El preset aplicado, mientras el documento de la foto sea el que dejó: otra edición, deshacer o rehacer lo quitan.
    var presetVigente: PresetAplicado? {
        guard let p = presetAplicado, p.foto == seleccion, documento == p.despues else { return nil }
        return p
    }

    /// Mientras se arrastra la cantidad: el preset (o la receta) sobre el documento de antes de aplicarlo, sin deshacer ni
    /// guardar.
    func previsualizarCantidad(_ cantidad: Double) {
        guard var p = presetVigente else { return }
        do {
            let d: Documento
            if let r = p.receta {
                d = .proceso2(try p.antes.pegando(r.revelado, grupos: r.grupos, cantidad: cantidad).documento)
            } else if let a = p.ajustes {
                d = .proceso2(try p.antes.conAjustes(a, cantidad: cantidad))
            } else {
                d = .proceso2(try p.antes.conPreset(p.id, cantidad: cantidad))
            }
            (p.cantidad, p.despues) = (cantidad, d)
            presetAplicado = p
            previsualizar(d)
        } catch { aviso = "Cantidad de «\(p.nombre)»: \(error)" }
    }

    /// Al soltar la cantidad: un paso de deshacer, y se guarda.
    func confirmarCantidad(desde anterior: Documento) {
        guard let p = presetAplicado else { return }
        confirmar(documento, desde: anterior, nombre: "Cantidad: \(p.nombre)")
        if documento != p.despues { presetAplicado = nil }
    }

    /// La conversión del negativo en «Simple» o «Avanzado».
    func cambiarAvanzado(_ on: Bool) {
        guard let r = revelado, r.avanzado != on else { return }
        do { confirmar(.proceso2(try r.conAvanzado(on)), desde: documento, nombre: "Conversión avanzada") } catch { aviso = "\(error)" }
    }

    /// Elige un perfil (I13.2): un paso de deshacer, y se guarda.
    func cambiarPerfil(_ id: String) {
        guard let r = revelado, aspecto?.perfil != id else { return }
        do { confirmar(.proceso2(try r.conPerfil(id)), desde: documento, nombre: "Perfil") } catch { aviso = "\(error)" }
    }

    /// El tratamiento en blanco y negro o en color (I13.2).
    func cambiarBlancoYNegro(_ on: Bool) {
        guard let r = revelado, aspecto?.tratamientoBn != on else { return }
        do { confirmar(.proceso2(try r.conBlancoYNegro(on)), desde: documento, nombre: "Blanco y negro") } catch { aviso = "\(error)" }
    }

    /// Asigna un perfil al original (o vuelve al del fichero con `nil`).
    func asignar(_ e: EspacioColor?) {
        guard let r = revelado, r.asignado != e else { return }
        do { confirmar(.proceso2(try r.asignando(e)), desde: documento, nombre: "Perfil asignado") } catch { aviso = "\(error)" }
    }

    /// «Pasar al revelado de 0.2»: una versión nueva con el revelado inicial de 0.2, que pasa a ser la actual; la de 0.1 se
    /// queda como estaba. El revelado de 0.1 no se traduce: es otro proceso, y la misma cifra no da la misma imagen.
    func pasarARevelado02() {
        guard let id = seleccion, edicion != nil, let b = biblioteca else { return }
        do {
            let inicial = try b.documentoInicial(foto: id)
            let usados = Set(try b.versiones(foto: id).map(\.name))
            var nombre = "Revelado 0.2", n = 2
            while usados.contains(nombre) { nombre = "Revelado 0.2 (\(n))"; n += 1 }
            _ = try b.crearVersion(foto: id, nombre: nombre, inicial)
            cambiarDeVersion(documento: .proceso2(inicial), foto: id)
        } catch { aviso = "No se pudo pasar al revelado de 0.2: \(error)" }
    }

    /// Elige otra versión de la foto como la actual. Cuál es la actual lo dice el modelo, no `v.current`: quien la pasa
    /// puede traer una copia de antes del último cambio (el guion la traía, y volver a la de 0.2 no hacía nada).
    func elegirVersion(_ v: VersionFoto) {
        guard let id = seleccion, let b = biblioteca, v.id != versiones.first(where: \.current)?.id else { return }
        do {
            _ = try b.elegirVersion(v.id)
            cambiarDeVersion(documento: try documentoDe(id), foto: id)
        } catch { aviso = "No se pudo elegir la versión: \(error)" }
    }

    /// Lo deshecho hasta aquí es de otra versión: deshacerlo guardaría su documento en ésta. Se vacía, como al cambiar de foto.
    func cambiarDeVersion(documento d: Documento, foto id: Int64) {
        undoManager?.removeAllActions(withTarget: self)
        documento = d
        versiones = (try? biblioteca?.versiones(foto: id)) ?? []
        // Si sigue o no al carrete es de cada versión: Studio lo dice de la actual (E4).
        if fotoSeleccionada?.roll_id != nil { siguen[id] = versiones.first(where: \.current)?.follows_roll ?? false }
        if let nuevas = try? biblioteca?.fotos() { fotos = nuevas }
        if let f = fotoSeleccionada, let s = revelador?.sesion { miniatura(de: f, sesion: s) }
        pedirRevelado()
    }

    // MARK: Revelado

    func pedirRevelado() {
        guard let r = revelador else { return }
        // Un paso de un arrastre puede ir a 0,6 del tamaño (I13.6, F4); el resto, a tamaño completo.
        let paso = arrastre.flatMap {
            escalaArrastre.escala(foto: seleccion ?? 0, control: $0, gpu: vistaPorGPU, visto: claveVista, ahora: Modelo.reloj())
        }
        let escala = paso ?? 1
        let lado: Int
        if let e = paso, let lienzo = lienzoVisor, let px = pixelesVisor {
            // T038: el borrador, al tamaño al que se dibuja la foto, sin pasar del lienzo (la regla de Lightcraft,
            // `region::plan`); antes iba a `ladoActual` (2560) se dibujara a lo que se dibujara.
            let nativo = Int(max(px.width, px.height))
            lado = min(ladoActual, ladoBorrador(dibujado: Double(nativo) * Double(aumento), lienzo: Double(max(lienzo.width, lienzo.height)),
                                                nativo: nativo, escala: e))
        } else {
            lado = escala < 1 ? max(1, Int((Double(ladoActual) * Double(escala)).rounded())) : ladoActual
        }
        ultimaEscala = escala
        ultimoLado = lado
        let doc = documento, sinRecorte = herramientaRecorte && revelado != nil
        // La marca de lo no capturado es del revelado recortado; con la herramienta abierta, no.
        let marca = marcaRecorte && !sinRecorte
        let t0 = DispatchTime.now().uptimeNanoseconds
        tareaHistograma?.cancel()
        // Pedida aquí mismo, no desde la tarea: la tarea espera al hilo principal, que tras cambiar el documento redibuja el
        // inspector (~13,7 ms con 12 MP); así el motor trabaja mientras tanto (I13.6, F3).
        let envio = r.pedirVista(doc, ladoMayor: lado, bits: 8, marcaRecorte: marca, sinRecorte: sinRecorte)
        tareaRevelado = Task {
            do {
                guard let res = try await envio.value else { return }
                guard r === revelador else { return }
                let t2 = DispatchTime.now().uptimeNanoseconds
                editada = res.imagen
                ultimoMotor = res.segundos
                ultimaLatencia = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e9
                ultimaEspera = (Double(res.inicio &- t0) / 1e9, Double(t2 &- res.fin) / 1e9, Double(t2) / 1e9)
                // Lo que tardó en llegar al modelo (el motor y el paso al hilo principal): el tiempo del borrador para
                // `EscalaArrastre`. Lightcraft suma además el fotograma que lo enseña, que aquí no se mide.
                claveVista &+= 1
                escalaArrastre.observar(clave: claveVista, ms: Double(t2 &- t0) / 1e6)
                vistaPorGPU = Modelo.gpu && res.gpu.gpu_fallback == nil && res.gpu.gpu_renders > 0
                ultimosRevelados = res.gpu.develop_renders
                ultimasEtapas = res.gpu.last_view_ms
                let e = res.gpu
                ultimaVistaPor = !Modelo.gpu ? "CPU (CEDAR_GPU=0)"
                    : e.gpu_fallback.map { "CPU (\($0))" } ?? (e.gpu_renders > 0 ? "GPU" : "CPU")
            } catch {
                aviso = "\(error)"
                return
            }
            // El histograma, después de la vista: el motor lo saca de ella (~2 ms). Pedido a la vez, llegaba antes que la
            // vista, revelaba el suyo por la CPU y la frenaba (I13.6, F2: el grano por la GPU, de 13,5 a 77 ms por paso).
            tareaHistograma = Task {
                if let h = try? await r.histograma(doc), r === revelador, !Task.isCancelled { histograma = h }
            }
            // T038: tras una vista en reposo del revelado de 0.2, el modelo de ruido de toda la foto que necesitará el primer
            // borrador de un arrastre (al lado que le da la regla de Lightcraft con la escala 1), calculado ya en el pool de
            // fondo del motor: el primer paso del ruido de color no lo paga (~30 ms de CPU a 2048 px). Con los mismos bits que
            // si lo calculara él (`tests/ruido_precalentado.rs`). Si el arrastre empieza antes de que acabe, lo calcula él.
            if paso == nil, revelado != nil, Modelo.gpu, let lienzo = lienzoVisor, let px = pixelesVisor {
                let nativo = Int(max(px.width, px.height))
                let ladoB = min(ladoActual, ladoBorrador(dibujado: Double(nativo) * Double(aumento),
                                                         lienzo: Double(max(lienzo.width, lienzo.height)), nativo: nativo, escala: 1))
                let sesion = r.sesion
                tareaPrecalentado?.cancel()
                tareaPrecalentado = Task {
                    let hecho = await Task.detached(priority: .utility) {
                        (try? sesion.precalentarRuido(doc, ladoMayor: ladoB, sinRecorte: sinRecorte)) ?? false
                    }.value
                    if hecho, r === revelador { precalentados += 1 }
                }
            }
        }
    }

    /// Lo que se enseña como «antes» (I13.2, D1): en 0.1, el original tal cual (el revelado neutro de 0.1); en 0.2, el
    /// revelado por defecto con la misma interpretación, como «Restablecer» (un negativo se ve convertido, no en negativo).
    /// `nil` si el motor no lo da: no se enseña otra cosa en su lugar.
    var documentoAntes: Documento? {
        guard let r = revelado else { return .proceso1(.neutro) }
        // Con el encuadre del revelado (el recorte, la orientación y la geometría): si no, las dos mitades de la comparación
        // enseñarían trozos distintos de la foto en el mismo sitio (I13.5, G3, DT047).
        return (try? r.sinRevelado().conGeometria(de: r)).map { .proceso2($0) }
    }

    /// Cómo se llama el «antes» en la interfaz.
    var nombreAntes: String { revelado == nil ? "Original" : "Antes" }

    private func antesCambiado() {
        if mostrandoAntes {
            if original == nil || documentoAntes != antesPedido { pedirOriginal() }
        } else {
            olvidarAntes()
        }
    }

    private func olvidarAntes() {
        original = nil
        histogramaOriginal = nil
        antesPedido = nil
    }

    private func pedirOriginal() {
        guard let r = reveladorOriginal else { return }
        guard let doc = documentoAntes else {
            aviso = "No se pudo calcular el «antes» de este revelado."
            return
        }
        antesPedido = doc
        pedidosAntes += 1
        let lado = ladoActual
        Task {
            if let res = try? await r.revelar(doc, ladoMayor: lado, bits: 8), r === reveladorOriginal, antesPedido == doc {
                original = res.imagen
            }
            if let h = try? await r.histograma(doc), r === reveladorOriginal, antesPedido == doc { histogramaOriginal = h }
        }
    }

    /// Para el guion: revela un documento con la sesión abierta y el tamaño de la vista, aparte (sin cancelar ni pisar el
    /// revelado de la vista ni el de la comparación).
    func revelarAparte(_ doc: Documento, marcaRecorte: Bool = false) async -> CGImage? {
        guard let s = revelador?.sesion else { return nil }
        let lado = ladoActual
        return await Task.detached { try? s.revelar(doc, ladoMayor: lado, bits: 8, marcaRecorte: marcaRecorte) }.value
    }

    /// El visor dice cuánto aumento tiene: si la vista reducida se queda corta, se revela a resolución completa.
    func aumentoCambiado(_ a: CGFloat) {
        aumento = a
        guard let info else { return }
        let lado = max(info.width, info.height)
        let necesario = Int((CGFloat(lado) * a).rounded(.up))
        if necesario > ladoActual && ladoActual < lado {
            ladoActual = lado
            pedirRevelado()
            if mostrandoAntes { pedirOriginal() }
        }
    }

    func lienzoCambiado(_ px: CGSize) { lienzoVisor = px.width > 0 && px.height > 0 ? px : nil }

    func zoom(_ z: Zoom) { peticionZoom = (z, peticionZoom.1 + 1) }

    // MARK: Exportación

    func exportar(formato: FormatoExportacion, a url: URL) async {
        guard let r = revelador else { return }
        do {
            ultimaExportacion = try await r.exportar(documento, a: url.path, formato: formato)
            if let id = seleccion { integridad = try? biblioteca?.comprobar(foto: id) }
        } catch { aviso = "No se exportó: \(error)" }
    }
}

/// Un preset de fábrica aplicado (I13.2, D4): de qué foto, con qué cantidad, sobre qué documento y qué dejó.
struct PresetAplicado: Equatable {
    let id: String
    let nombre: String
    /// Una receta propia (I13.4, X9, DT043): su revelado guardado y sus grupos; `nil` en un preset de fábrica.
    var receta: RecetaConCantidad? = nil
    /// Los de un preset importado de Lightroom (T047); `nil` en uno de fábrica.
    var ajustes: String? = nil
    let foto: Foto.ID
    var cantidad: Double
    let antes: DocumentoRevelado
    var despues: Documento
}

/// Lo que hace falta para rehacer una receta propia con otra cantidad: su revelado guardado y sus grupos.
struct RecetaConCantidad: Equatable {
    let revelado: DocumentoRevelado
    let grupos: [String]
}
