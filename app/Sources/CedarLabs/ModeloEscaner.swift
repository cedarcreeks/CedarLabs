import AppKit
import CedarKit
import Foundation
import CedarScanKit
import CedarScanUI

/// B2 de la beta (DT063): escanear con el Epson V100 desde Studio, con la ventana de CedarScan (`CedarScanUI`, el mismo
/// autor) sobre el driver ICA de Epson. Cada fichero escaneado es un original de la biblioteca: entra en el carrete elegido
/// con el número siguiente y con su escaneo apuntado (§26.4). Los ficheros se quedan donde los dejó el escáner, como los
/// importados: la biblioteca los guarda por referencia.
extension Modelo {
    /// CedarLabs invierte los negativos en el revelado, así que la película se escanea en bruto; las diapositivas y la cama,
    /// tal cual.
    static let fuentesEscaner: [Source] = [.rawFilm, .positiveFilm, .flatbed]

    /// Donde van los escaneos si no se elige otra carpeta.
    static var carpetaEscaneos: URL {
        FileManager.default.urls(for: .picturesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("CedarLabs", isDirectory: true).appendingPathComponent("Escaneos", isDirectory: true)
    }

    /// La unidad del escáner con la que se hizo, en los términos de la biblioteca.
    static func modoEscaneo(_ s: Source) -> String {
        switch s {
        case .flatbed: return "flatbed"
        case .positiveFilm: return "positive_transparency"
        case .colorNegative, .bwNegative, .rawFilm: return "negative_transparency"
        }
    }

    /// El escáner como se apunta en la biblioteca: con el driver, si es el propio. Los tonos dependen de él, y con el tiempo el
    /// nombre del aparato solo no diría con cuál se hizo (T044).
    static func nombreEscaner(_ e: AppModel) -> String {
        e.usesOwnDriver ? "\(e.scannerName) (driver de CedarScan)" : e.scannerName
    }

    /// El escáner, creado y conectado la primera vez; las siguientes, se reconecta si no está listo.
    func preparaEscaner(prefijo: String = "v100.", carpeta: URL? = nil) -> AppModel {
        if let e = escaner {
            // `.searching`: ya se está conectando. Una segunda conexión a la vez que la primera acababa en «no conectado» a
            // mitad de la vista previa, y el escaneo no arrancaba (21-dic, 4 veces, siempre con el driver parado).
            if ![.ready, .busy, .searching].contains(e.phase) { Task { await e.connect() } }
            return e
        }
        // CedarScan sale en inglés por defecto (su D10); dentro de CedarLabs, en español salvo que se elija otro en su ventana
        UserDefaults.standard.register(defaults: [Tx.languageKey: Language.es.rawValue])
        let e = AppModel(sources: Modelo.fuentesEscaner, folder: carpeta ?? Modelo.carpetaEscaneos, defaultsPrefix: prefijo)
        e.onScanned = { [weak self, weak e] ficheros, ajustes in
            guard let self else { return nil }
            return try await self.entrarEscaneos(ficheros, ajustes, escaner: e.map(Modelo.nombreEscaner) ?? "Epson V100")
        }
        escaner = e
        Task { await e.connect() }
        return e
    }

    func abrirEscaner() {
        _ = preparaEscaner()
        if let c = carreteEscaneo, !carretes.contains(where: { $0.id == c }) { carreteEscaneo = nil }
        hojaEscaner = true
    }

    /// Mete cada fichero en la biblioteca, en el carrete elegido (o suelto) y en el orden del escaneo, con su escaneo
    /// apuntado; devuelve lo que dice la barra de estado del escáner. Un fichero que falla no para los demás: se dice cuál.
    func entrarEscaneos(_ ficheros: [ScannedFile], _ ajustes: ScanSettings, escaner nombre: String) async throws -> String? {
        guard let biblioteca else { throw CedarError(codigo: 99, mensaje: "sin biblioteca: los escaneos están en la carpeta, sin importar") }
        let fecha = Int64(Date().timeIntervalSince1970)
        let modo = Modelo.modoEscaneo(ajustes.source)
        let carrete = carreteEscaneo
        var entradas: [Foto] = []
        var fallos: [String] = []
        for f in ficheros {
            do {
                let s = try await Revelador.abrir(f.url.path)
                let nueva = try biblioteca.anadir(s, carrete: carrete)
                let foto = try biblioteca.apuntarEscaneo(
                    foto: nueva.id, escaner: nombre, ppp: ajustes.resolution, modo: modo, fecha: fecha)
                entradas.append(foto)
                miniatura(de: foto, sesion: s)
            } catch { fallos.append("\(f.url.lastPathComponent): \(error)") }
        }
        recargarBiblioteca()
        entran(entradas)
        let destino = carrete.flatMap { id in carretes.first { $0.id == id }?.name }.map { "en el carrete «\($0)»" } ?? "sueltas"
        if !fallos.isEmpty {
            aviso = "Escaneadas pero sin entrar en la biblioteca: " + fallos.joined(separator: "; ")
            return "\(entradas.count) de \(ficheros.count) en la biblioteca, \(destino); las demás, en la carpeta (ver el aviso)"
        }
        return entradas.count == 1 ? "1 escaneada, \(destino)" : "\(entradas.count) escaneadas, \(destino)"
    }
}
