import CoreGraphics
import Foundation

/// Una foto de muestra (T055): neutra, de dominio público y pequeña, dentro de la app. Su procedencia, en `THIRD_PARTY.md`.
public struct FotoMuestra: Identifiable, Hashable, Sendable {
    /// El nombre del fichero, sin extensión.
    public let id: String
    public let nombre: String

    public static let todas: [FotoMuestra] = [
        .init(id: "retrato_sol", nombre: "Retrato al sol"), .init(id: "retrato_interior", nombre: "Retrato en interior"),
        .init(id: "paisaje", nombre: "Paisaje"), .init(id: "mercado", nombre: "Mercado"),
        .init(id: "fachada", nombre: "Fachada"), .init(id: "noche", nombre: "Noche"),
    ]

    /// Dentro de la app empaquetada, sólo las suyas: si faltan, que se vea, y no que salgan las del repo de quien la hizo.
    public static let carpeta: URL = {
        let dentro = (Bundle.main.resourceURL ?? Bundle.main.bundleURL).appendingPathComponent("muestras", isDirectory: true)
        #if DEBUG  // las comprobaciones, que no van en un .app; en la app, `#filePath` dejaría dentro la ruta de quien la compila (T058)
        if !Bundle.main.bundlePath.hasSuffix(".app") {
            return URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
                .appendingPathComponent("Resources/muestras", isDirectory: true)
        }
        #endif
        return dentro
    }()

    public var url: URL { Self.carpeta.appendingPathComponent(id + ".jpg") }
}

/// Lo que se le pone a una foto de muestra.
public enum EstiloMuestra: Hashable, Sendable {
    case original
    /// Un preset de fábrica, por su id. Una receta de cámara es el suyo.
    case fabrica(String)
    /// Un preset importado de Lightroom: el id de su fichero y sus ajustes.
    case importado(id: String, ajustes: String)

    /// El documento que tendría la foto en el Darkroom: el neutro, con el que empieza una recién importada, y el preset al 100 %.
    public func documento() throws -> DocumentoRevelado {
        let neutro = try DocumentoRevelado.neutro()
        switch self {
        case .original: return neutro
        case let .fabrica(id): return try neutro.conPreset(id, cantidad: 100)
        case let .importado(_, ajustes): return try neutro.conAjustes(ajustes, cantidad: 100)
        }
    }
}

/// Revela las muestras con el motor, fuera del hilo principal. Cada foto se abre una vez, la primera que se pide.
public actor Muestrario {
    public struct Imagen: @unchecked Sendable { public let cg: CGImage }

    private let gpu: Bool
    private var sesiones: [FotoMuestra: Task<SesionMotor, Error>] = [:]
    /// De cuatro en cuatro: la rejilla con todos los presets pide decenas a la vez, y cada una ya reparte su trabajo.
    private let cola: OperationQueue = {
        let c = OperationQueue()
        c.maxConcurrentOperationCount = 4
        c.qualityOfService = .userInitiated
        return c
    }()

    public init(gpu: Bool) { self.gpu = gpu }

    /// `lado`, el mayor en píxeles; nunca más de lo que mide la foto.
    public func imagen(_ foto: FotoMuestra, _ estilo: EstiloMuestra, lado: Int) async throws -> Imagen {
        let s = try await sesion(foto)
        try Task.checkCancellation()
        let doc = try estilo.documento()
        let l = min(lado, max(s.info.width, s.info.height))
        return try await withCheckedThrowingContinuation { cont in
            cola.addOperation { cont.resume(with: Result { Imagen(cg: try s.revelar(doc, ladoMayor: l)) }) }
        }
    }

    private func sesion(_ foto: FotoMuestra) async throws -> SesionMotor {
        if let t = sesiones[foto] { return try await t.value }
        let gpu = self.gpu
        let t = Task {
            let s = try await Revelador.abrir(foto.url.path)
            s.usarGPU(gpu)
            return s
        }
        sesiones[foto] = t
        return try await t.value
    }
}
