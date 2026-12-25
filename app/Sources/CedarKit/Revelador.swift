import CoreGraphics
import Foundation
import os

/// El revelado de una imagen, fuera del hilo principal (DT009, §36.20). Cada petición lleva un número de generación: la
/// nueva cancela la anterior en el motor y un resultado viejo nunca se entrega (no pisa al nuevo).
public actor Revelador {
    /// Inmutable y `Sendable` (el motor admite varios hilos sobre una sesión): se lee sin pasar por el actor.
    public nonisolated let sesion: SesionMotor
    /// El número de la última petición y la cancelación de la que está en curso, con un candado y no en el actor: así
    /// `pedirVista` los fija en el momento de la llamada (I13.6, F3).
    private nonisolated let estado = OSAllocatedUnfairLock(initialState: Estado())
    private struct Estado: Sendable {
        var generacion = 0
        var enCurso: Cancelacion?
    }

    public init(sesion: SesionMotor) { self.sesion = sesion }

    /// Lo que se ve en vez de la foto tal cual: dónde llega una máscara, en rojo (T069), o un color cogido, con lo demás en gris (T081).
    public enum LoDeEncima: Equatable, Sendable { case mascara(Int64, ColorMascara), alcance(Int), control(String), motas(Int) }

    public struct Resultado: @unchecked Sendable {
        public let imagen: CGImage
        public let generacion: Int
        /// Lo que tardó el motor (sin la espera en la cola del actor).
        public let segundos: Double
        /// Lo que dice la sesión de la GPU justo después de esta vista (I13.6, F2), leído en el mismo hilo que la reveló:
        /// sus estadísticas pueden esperar a un candado del motor, y en el hilo principal lo pararían.
        public let gpu: EstadoGPU
        /// Cuándo empezó y acabó el motor (`DispatchTime`, ns): con la hora de la petición y la de la entrega dicen cuánto
        /// se esperó antes y después del motor (I13.6, el sobrecoste de la app).
        public let inicio: UInt64
        public let fin: UInt64
    }

    /// La vista, pedida en el acto (I13.6, F3): el número de la petición, la cancelación de la anterior y el envío del trabajo
    /// a un hilo del sistema pasan dentro de esta llamada, sin esperar a ningún actor ni al hilo principal. Antes salía de
    /// una tarea del hilo principal y esperaba a que SwiftUI acabara de redibujar el inspector tras el cambio del documento:
    /// ~13,7 ms de cada vista de 12 MP (medido en el guion de A8). Devuelve `nil` si una petición posterior la dejó vieja.
    /// Con `sinRecorte`, la vista de la herramienta de recorte (la foto entera sin recortar; sólo el revelado de 0.2); con
    /// `encima`, una máscara en rojo o lo que alcanza un color cogido.
    public nonisolated func pedirVista(_ doc: any DocumentoMotor, ladoMayor: Int, bits: Int = 8, marcaRecorte: Bool = false,
                                       sinRecorte: Bool = false, encima: LoDeEncima? = nil) -> Task<Resultado?, Error>
    {
        let c = Cancelacion()
        let mia = estado.withLock { e in
            e.generacion += 1
            e.enCurso?.cancelar()
            e.enCurso = c
            return e.generacion
        }
        let sesion = self.sesion, estado = self.estado
        let promesa = Promesa<Result<Salida, Error>>()
        DispatchQueue.global(qos: .userInitiated).async {
            let t0 = DispatchTime.now().uptimeNanoseconds
            do {
                let img: CGImage
                if sinRecorte, let d = Revelador.revelado(doc) {
                    img = try sesion.revelarSinRecorte(d, ladoMayor: ladoMayor, cancelacion: c, paraPantalla: true)
                } else if let e = encima, let d = Revelador.revelado(doc) {
                    switch e {
                    case .mascara(let id, let color): img = try sesion.revelarConMascara(d, mascara: id, color: color, ladoMayor: ladoMayor, cancelacion: c, paraPantalla: true)
                    case .alcance(let i): img = try sesion.revelarAlcance(d, punto: i, ladoMayor: ladoMayor, cancelacion: c, paraPantalla: true)
                    case .control(let id): img = try sesion.revelarControl(d, control: id, ladoMayor: ladoMayor, cancelacion: c, paraPantalla: true)
                    case .motas(let n): img = try sesion.revelarMotas(d, sensibilidad: n, ladoMayor: ladoMayor, cancelacion: c, paraPantalla: true)
                    }
                } else {
                    img = try sesion.revelar(doc, ladoMayor: ladoMayor, bits: bits, marcaRecorte: marcaRecorte, cancelacion: c,
                                             paraPantalla: true)
                }
                let t1 = DispatchTime.now().uptimeNanoseconds
                promesa.cumplir(.success(Salida(imagen: img, inicio: t0, fin: t1, gpu: sesion.estadoGPU)))
            } catch {
                promesa.cumplir(.failure(error))
            }
        }
        return Task.detached(priority: .userInitiated) {
            let r = await promesa.valor()
            guard mia == estado.withLock({ $0.generacion }) else { return nil }
            switch r {
            case let .success(s):
                return Resultado(imagen: s.imagen, generacion: mia, segundos: Double(s.fin - s.inicio) / 1e9, gpu: s.gpu,
                                 inicio: s.inicio, fin: s.fin)
            case let .failure(e as CedarError) where e.tipo == .cancelado: return nil
            case let .failure(e): throw e
            }
        }
    }

    /// Revela con la última edición (como `pedirVista`, esperando el resultado). Devuelve `nil` si una petición posterior la
    /// dejó vieja.
    public nonisolated func revelar(_ doc: any DocumentoMotor, ladoMayor: Int, bits: Int = 8, marcaRecorte: Bool = false,
                                    sinRecorte: Bool = false) async throws -> Resultado?
    {
        try await pedirVista(doc, ladoMayor: ladoMayor, bits: bits, marcaRecorte: marcaRecorte, sinRecorte: sinRecorte).value
    }

    /// Lo que el hilo del sistema entrega de una vista.
    private struct Salida: @unchecked Sendable {
        let imagen: CGImage
        let inicio: UInt64
        let fin: UInt64
        let gpu: EstadoGPU
    }

    /// El revelado de 0.2 de un documento, si lo es.
    static func revelado(_ doc: any DocumentoMotor) -> DocumentoRevelado? {
        if let d = doc as? DocumentoRevelado { return d }
        if case let .proceso2(d)? = doc as? Documento { return d }
        return nil
    }

    public func histograma(_ doc: any DocumentoMotor) async throws -> Histograma {
        let sesion = self.sesion
        return try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                cont.resume(with: Result { try sesion.histograma(doc) })
            }
        }
    }

    public func exportar(_ doc: any DocumentoMotor, a destino: String, formato: FormatoExportacion) async throws
        -> InformeExportacion
    {
        let sesion = self.sesion
        return try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                cont.resume(with: Result { try sesion.exportar(doc, a: destino, formato: formato) })
            }
        }
    }

    /// Abre una imagen fuera del hilo principal.
    public static func abrir(_ ruta: String) async throws -> SesionMotor {
        try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async { cont.resume(with: Result { try SesionMotor(ruta: ruta) }) }
        }
    }
}

/// Un valor que llega de un hilo del sistema y se espera desde una tarea (I13.6, F3): el segundo en llegar, el que entrega o
/// el que espera, es quien lo pasa. Se cumple una sola vez.
final class Promesa<T: Sendable>: Sendable {
    private let estado = OSAllocatedUnfairLock<(valor: T?, espera: CheckedContinuation<T, Never>?)>(initialState: (nil, nil))

    func cumplir(_ v: T) {
        let espera = estado.withLock { e -> CheckedContinuation<T, Never>? in
            if let c = e.espera {
                e.espera = nil
                return c
            }
            e.valor = v
            return nil
        }
        espera?.resume(returning: v)
    }

    func valor() async -> T {
        await withCheckedContinuation { c in
            let ya = estado.withLock { e -> T? in
                if let v = e.valor { return v }
                e.espera = c
                return nil
            }
            if let ya { c.resume(returning: ya) }
        }
    }
}
