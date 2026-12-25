import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Acercar con un clic donde se pulsa, mover la foto con la mano y el navegador (T092), como la lupa de Lightcraft.

/// Lo que se ve de la foto activa y la mano prestada. Fuera del modelo: mover la foto sólo rehace el marco del navegador (DT124).
@MainActor @Observable final class ManoVisor {
    /// Lo que se ve, de 0 a 1; `nil`, entera.
    private(set) var marco: CGRect?
    @ObservationIgnored private(set) var prestada = ManoPrestada()
    @ObservationIgnored private weak var visor: ScrollVisor?

    /// El visor de la foto activa se ha movido, o ha cambiado de tamaño.
    func mirar(_ v: ScrollVisor) {
        visor = v
        let nuevo = v.documentView.flatMap { ClicZoom.marco(visible: v.contentView.bounds, documento: $0.frame.size) }
        if nuevo != marco { marco = nuevo }
    }

    /// Lleva el centro de lo que se ve a un punto de la foto, de 0 a 1; en el borde, hasta donde haya foto.
    func centrar(en p: CGPoint) {
        guard let v = visor, let d = v.documentView?.frame.size else { return }
        v.contentView.scroll(to: EncuadreVisor(centro: p, aumento: v.magnification).origen(documento: d, hueco: v.contentView.frame.size, aumento: v.magnification))
        v.reflectScrolledClipView(v.contentView)
    }

    func baja(_ t: Double) { prestada.baja(t); cursorAlDia() }
    func usar() { prestada.usar() }
    func sube(_ t: Double) -> Bool {
        defer { cursorAlDia() }
        return prestada.sube(t)
    }
    func soltar() {
        guard prestada.puesta else { return }
        prestada.soltar()
        cursorAlDia()
    }
    /// El cursor cambia al apretar la barra, sin esperar a que se mueva el puntero.
    private func cursorAlDia() { (visor?.documentView as? LienzoVisor)?.cursorDeLaMano() }
}

extension Modelo {
    static let claveFijaEncima = CommandLine.arguments.contains("--guion") ? "guion.fijaEncima" : "fijaEncima"
    static let claveGuiaFoto = CommandLine.arguments.contains("--guion") ? "guion.guiaEnLaFoto" : "guiaEnLaFoto"
    static let claveCuentagotas = CommandLine.arguments.contains("--guion") ? "guion.cuentagotas" : "cuentagotas"
    static let claveNavegador = CommandLine.arguments.contains("--guion") ? "guion.navegador" : "navegador"

    /// La barra espaciadora en Darkroom: con una herramienta abierta presta la mano hasta que sube; sin ella, acerca o aleja en el centro. En
    /// un campo escribe un espacio, y con el foco del teclado en un botón, lo pulsa.
    func teclaMano(_ e: NSEvent) -> Bool {
        guard e.keyCode == 49, espacio == .darkroom, hayFoto, atiende(e), !focoEnUnControl(e.window),
              let l = acople.activo?.documentView as? LienzoVisor else { return false }
        if e.isARepeat { return true }
        if l.sinHerramienta { zoom(.alternar) } else if !l.apretado { acople.mano.baja(e.timestamp) }
        return true
    }

    func teclaManoSube(_ e: NSEvent) -> Bool {
        guard e.keyCode == 49, acople.mano.prestada.puesta else { return false }
        if acople.mano.sube(e.timestamp), hayFoto, !hojaDelante { zoom(.alternar) }
        return true
    }

    private func focoEnUnControl(_ w: NSWindow?) -> Bool {
        guard let r = w?.firstResponder, r !== w, !(r is LienzoVisor) else { return false }
        return r is NSControl || NSApp.isFullKeyboardAccessEnabled
    }
}

/// La foto en pequeño con el marco de lo que se ve (`view.navigator`): se arrastra, o se pulsa donde se quiere mirar. Sólo con la foto
/// ampliada, y sólo si la miniatura tiene la forma de lo que hay en el visor: recortando se ve la foto entera, y la miniatura es el recorte.
struct NavegadorVisor: View {
    var m: Modelo
    var mano: ManoVisor
    /// Lo que va del puntero al centro del marco, si se cogió por dentro.
    @Estado private var agarre: CGSize?
    static let lado = 150.0

    var body: some View {
        if let marco = mano.marco, let id = m.seleccion, let img = m.miniaturas[id], let tam = Self.tamano(img, m.pixelesVisor) {
            Image(decorative: img, scale: 1).resizable().interpolation(.high)
                .frame(width: tam.width, height: tam.height)
                .overlay(alignment: .topLeading) {
                    Rectangle().strokeBorder(.white, lineWidth: 1.5).shadow(color: .black, radius: 1)
                        .frame(width: max(marco.width * tam.width, 4), height: max(marco.height * tam.height, 4))
                        .offset(x: marco.minX * tam.width, y: marco.minY * tam.height)
                }
                .clipped()
                .border(.black.opacity(0.6))
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                    let s = CGPoint(x: g.startLocation.x / tam.width, y: g.startLocation.y / tam.height)
                    let a = agarre ?? (marco.contains(s) ? CGSize(width: s.x - marco.midX, height: s.y - marco.midY) : .zero)
                    if agarre == nil { agarre = a }
                    mano.centrar(en: CGPoint(x: g.location.x / tam.width - a.width, y: g.location.y / tam.height - a.height))
                }.onEnded { _ in agarre = nil })
                .padding(12)
                .help("Lo que se ve de la foto. Arrastra el marco, o pulsa donde quieras mirar.")
                .accessibilityLabel("Navegador")
        }
    }

    /// A lo que se enseña la miniatura; `nil` si no es de la forma de la foto del visor.
    static func tamano(_ img: CGImage, _ foto: CGSize?) -> CGSize? {
        guard let f = foto, f.width > 0, f.height > 0, img.width > 0, img.height > 0 else { return nil }
        // La miniatura redondea su lado corto a un píxel.
        let (a, b) = (Double(img.width) / Double(img.height), f.width / f.height)
        guard abs(a / b - 1) <= 1.5 / Double(min(img.width, img.height)) else { return nil }
        let e = lado / max(f.width, f.height)
        return CGSize(width: f.width * e, height: f.height * e)
    }
}
