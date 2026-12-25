import AppKit
import ObjectiveC

/// Ensayar con la pantalla bloqueada (`CEDAR_SIN_MIRAR=1`, sólo con `--guion`): macOS no deja a la app ponerse delante, y una ventana que no lo
/// está se come el primer clic, no recibe las teclas, no atiende a sus botones y no pone sus cursores. Aquí se les dice que sí lo está. Sirve
/// para encontrar fallos de noche; dar una cosa por ensayada pide la ventana de verdad.
@MainActor enum SinMirar {
    static let puesto = ProcessInfo.processInfo.environment["CEDAR_SIN_MIRAR"] == "1" && CommandLine.arguments.contains("--guion")

    // MARK: los vigilantes de sucesos

    private typealias Atiende = @convention(block) (NSEvent) -> NSEvent?
    private final class Vigilante: NSObject, @unchecked Sendable {
        let mascara: UInt64, atiende: Atiende
        init(_ m: UInt64, _ a: @escaping Atiende) { (mascara, atiende) = (m, a) }
    }
    private static var vigilantes: [Vigilante] = []
    /// AppKit los llama según su dirección en memoria, que cambia de un arranque a otro (medido el 25-dic): a la app no puede importarle el
    /// orden. `CEDAR_ORDEN=reves` los llama del último al primero.
    private static let reves = ProcessInfo.processInfo.environment["CEDAR_ORDEN"] == "reves"

    /// Antes de que la app ponga el primero: sus vigilantes van a una lista de aquí, y los sucesos pasan por ella.
    static func preparar() {
        guard puesto, let meta = object_getClass(NSEvent.self),
              let poner = class_getInstanceMethod(meta, NSSelectorFromString("addLocalMonitorForEventsMatchingMask:handler:")),
              let quitar = class_getInstanceMethod(meta, NSSelectorFromString("removeMonitor:")),
              let mandar = class_getInstanceMethod(NSApplication.self, #selector(NSApplication.sendEvent(_:))) else { return }
        let nuevo: @convention(block) (AnyObject, UInt64, @escaping Atiende) -> AnyObject = { _, m, a in
            let v = Vigilante(m, a)
            MainActor.assumeIsolated { vigilantes.append(v) }
            return v
        }
        method_setImplementation(poner, imp_implementationWithBlock(nuevo))
        typealias Quita = @convention(c) (AnyObject, Selector, AnyObject) -> Void
        let quitaAppKit = unsafeBitCast(method_getImplementation(quitar), to: Quita.self)
        let fuera: @convention(block) (AnyObject, AnyObject) -> Void = { c, v in
            if let v = v as? Vigilante { MainActor.assumeIsolated { vigilantes.removeAll { $0 === v } } } else { quitaAppKit(c, NSSelectorFromString("removeMonitor:"), v) }
        }
        method_setImplementation(quitar, imp_implementationWithBlock(fuera))
        typealias Manda = @convention(c) (NSApplication, Selector, NSEvent) -> Void
        let mandaAppKit = unsafeBitCast(method_getImplementation(mandar), to: Manda.self)
        let manda: @convention(block) (NSApplication, NSEvent) -> Void = { app, e in
            nonisolated(unsafe) let entra = e
            nonisolated(unsafe) var sale: NSEvent?
            MainActor.assumeIsolated { sale = pasar(entra) }
            if let sale { mandaAppKit(app, #selector(NSApplication.sendEvent(_:)), sale) }
        }
        method_setImplementation(mandar, imp_implementationWithBlock(manda))
    }

    /// El suceso, por los vigilantes y, si es una tecla que nadie quiere, a la ventana; `nil` si ya está atendido.
    private static func pasar(_ e: NSEvent) -> NSEvent? {
        var e = e
        for v in reves ? vigilantes.reversed() : vigilantes where v.mascara & (1 << UInt64(e.type.rawValue)) != 0 && vigilantes.contains(where: { $0 === v }) {
            guard let sigue = v.atiende(e) else { return nil }
            e = sigue
        }
        guard let w = delante else { return e }
        switch e.type {
        case .leftMouseDown:
            if let v = w.contentView?.superview?.hitTest(e.locationInWindow), let c = object_getClass(v), aceptan.insert(ObjectIdentifier(c)).inserted { aceptarElPrimerClic(c) }
            return e
        // Las de ⌘ las reparte la aplicación por el menú; las demás van a la ventana que tiene el teclado de verdad, y no la hay.
        case .keyDown, .keyUp:
            guard e.modifierFlags.isDisjoint(with: [.command, .control]) else { return e }
            // Donde se escribe o hay un control, la tecla es suya; si no, puede ser un atajo del menú sin ⌘.
            let suya = w.firstResponder is NSText || w.firstResponder is NSControl
            if suya || e.type == .keyUp || NSApp.mainMenu?.performKeyEquivalent(with: e) != true { w.sendEvent(e) }
            return nil
        default: return e
        }
    }

    // MARK: la ventana

    /// La que tendría el teclado: la hoja, si hay una delante.
    private static var delante: NSWindow? {
        let w = (NSApp.orderedWindows + NSApp.windows).first { $0.isVisible && !$0.isSheet && $0.styleMask.contains(.titled) }
        return w?.attachedSheet ?? w
    }

    static func poner() {
        guard puesto else { return }
        cambiar(NSWindow.self, "isKeyWindow") { (w: NSWindow) in w === delante }
        cambiar(NSWindow.self, "isMainWindow") { (w: NSWindow) in w === delante || w.attachedSheet != nil }
        cambiar(NSApplication.self, "isActive") { (_: NSApplication) in true }
        if let m = class_getInstanceMethod(NSApplication.self, NSSelectorFromString("keyWindow")) {
            let b: @convention(block) (NSApplication) -> NSWindow? = { _ in MainActor.assumeIsolated { delante } }
            method_setImplementation(m, imp_implementationWithBlock(b))
        }
        aceptarElPrimerClic(NSView.self)
        // Con la ventana delante siempre llega algún suceso, y al acabar cada uno se cierra el paso de deshacer; aquí no llega ninguno, y dos
        // gestos seguidos quedaban en un solo paso.
        Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { _ in
            MainActor.assumeIsolated {
                if let e = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0) {
                    NSApp.postEvent(e, atStart: false)
                }
            }
        }
        NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: NSApp)
        if let w = delante {
            NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: w)
            NotificationCenter.default.post(name: NSWindow.didBecomeMainNotification, object: w)
        }
    }

    /// Con la pantalla bloqueada AppKit no le dice a una vista que ponga sus zonas de seguir el puntero.
    static func zonas(_ v: NSView) {
        if puesto, v.trackingAreas.isEmpty { v.updateTrackingAreas() }
    }

    private static var aceptan: Set<ObjectIdentifier> = []
    /// El primer clic en una ventana sin foco sólo la trae delante, y quien lo decide es AppKit por dentro: se acepta siempre.
    private static func aceptarElPrimerClic(_ c: AnyClass) {
        let s = #selector(NSView.acceptsFirstMouse(for:))
        guard let m = class_getInstanceMethod(c, s) else { return }
        let b: @convention(block) (NSView, NSEvent?) -> Bool = { _, _ in true }
        class_replaceMethod(c, s, imp_implementationWithBlock(b), method_getTypeEncoding(m))
    }

    private static func cambiar<T: AnyObject>(_ c: AnyClass, _ que: String, _ f: @escaping @MainActor (T) -> Bool) {
        guard let m = class_getInstanceMethod(c, NSSelectorFromString(que)) else { return }
        let b: @convention(block) (AnyObject) -> Bool = { o in MainActor.assumeIsolated { (o as? T).map(f) ?? false } }
        method_setImplementation(m, imp_implementationWithBlock(b))
    }
}
