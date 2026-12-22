import Darwin
import Foundation

/// Qué hace el hilo principal, muestreado desde otro hilo cada milisegundo (T036): para saber qué hay en un parón concreto,
/// que `sample` no separa del resto. Sólo con `CEDAR_MUESTREO=1`; el guion lo escribe junto a su informe y
/// `scripts/paron.py` compara los pasos parados con los normales.
///
/// Con el hilo principal suspendido no se puede reservar memoria (podría tener él el candado de `malloc`): todo va a un
/// búfer reservado antes, y los nombres se buscan al final.
final class MuestreoHilo: @unchecked Sendable {
    static let pedido = ProcessInfo.processInfo.environment["CEDAR_MUESTREO"] == "1"
    static let fondo = 96
    private let tope = 60_000
    private let marcos: UnsafeMutablePointer<UInt>
    private let cuantos: UnsafeMutablePointer<Int32>
    private let instantes: UnsafeMutablePointer<Double>
    private var n = 0
    private var parar = false
    private let hilo = pthread_mach_thread_np(pthread_self())
    private let techo = UInt(bitPattern: pthread_get_stackaddr_np(pthread_self()))
    private let suelo = UInt(bitPattern: pthread_get_stackaddr_np(pthread_self())) - UInt(pthread_get_stacksize_np(pthread_self()))
    private let acabado = DispatchSemaphore(value: 0)

    /// Hay que crearlo en el hilo principal: es el que mira.
    @MainActor init() {
        marcos = .allocate(capacity: tope * Self.fondo)
        marcos.initialize(repeating: 0, count: tope * Self.fondo)  // las páginas, tocadas antes
        cuantos = .allocate(capacity: tope)
        cuantos.initialize(repeating: 0, count: tope)
        instantes = .allocate(capacity: tope)
        instantes.initialize(repeating: 0, count: tope)
    }

    func empezar() {
        Thread.detachNewThread { [self] in
            pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0)
            while !parar, n < tope {
                muestra()
                usleep(1000)
            }
            acabado.signal()
        }
    }

    private func muestra() {
        let mascara: UInt = 0x0000_7FFF_FFFF_FFFF  // sin la firma de punteros de las bibliotecas del sistema
        guard thread_suspend(hilo) == KERN_SUCCESS else { return }
        var e = arm_thread_state64_t()
        var c = mach_msg_type_number_t(MemoryLayout<arm_thread_state64_t>.size / MemoryLayout<UInt32>.size)
        let r = withUnsafeMutablePointer(to: &e) {
            $0.withMemoryRebound(to: natural_t.self, capacity: Int(c)) { thread_get_state(hilo, ARM_THREAD_STATE64, $0, &c) }
        }
        let fila = marcos + n * Self.fondo
        var k = 0
        if r == KERN_SUCCESS {
            fila[0] = UInt(e.__pc) & mascara
            fila[1] = UInt(e.__lr) & mascara
            k = 2
            var fp = UInt(e.__fp)
            while k < Self.fondo, fp >= suelo, fp + 16 <= techo, fp & 7 == 0, let p = UnsafePointer<UInt>(bitPattern: fp) {
                fila[k] = p[1] & mascara
                k += 1
                let sig = p[0]
                if sig <= fp { break }
                fp = sig
            }
        }
        thread_resume(hilo)
        instantes[n] = ProcessInfo.processInfo.systemUptime
        cuantos[n] = Int32(k)
        n += 1
    }

    /// Para y escribe `muestreo.json`: por muestra, su instante (segundos de `systemUptime`) y sus marcos, del de dentro al de
    /// fuera, como índices de `simbolos`.
    func acabar(en url: URL, pasos: [[String: Any]]) {
        parar = true
        acabado.wait()
        var indice: [UInt: Int] = [:], simbolos: [String] = [], filas: [[Int]] = []
        for i in 0..<n {
            filas.append((0..<Int(cuantos[i])).map { k in
                let pc = marcos[i * Self.fondo + k]
                if let j = indice[pc] { return j }
                var d = Dl_info()
                var s = String(format: "0x%lx", pc)
                if dladdr(UnsafeRawPointer(bitPattern: pc), &d) != 0 {
                    let img = d.dli_fname.map { URL(fileURLWithPath: String(cString: $0)).lastPathComponent } ?? "?"
                    s = "\(img) \(d.dli_sname.map { String(cString: $0) } ?? "?")"
                }
                indice[pc] = simbolos.count
                simbolos.append(s)
                return simbolos.count - 1
            })
        }
        let o: [String: Any] = ["instantes": (0..<n).map { instantes[$0] }, "marcos": filas, "simbolos": simbolos, "pasos": pasos]
        try? JSONSerialization.data(withJSONObject: o).write(to: url)
    }
}
