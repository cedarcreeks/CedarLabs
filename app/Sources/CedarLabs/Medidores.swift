import CedarDesignSystem
import CedarKit
import SwiftUI

/// La forma de onda o el vectorscopio (T086), con sus marcas y el punto que hay bajo el puntero. Cada vista lee sólo lo suyo del
/// modelo: mover el puntero no redibuja el inspector.
struct DibujoMedidor: View {
    let m: Modelo
    private static let guias = try? GuiasMedidores.delMotor()

    var body: some View {
        ZStack {
            Color(.sRGB, white: 26.0 / 255)
            if let img = m.dibujoMedidor {
                Image(decorative: img, scale: 1).resizable().interpolation(.medium)
            }
            if let g = Self.guias { MarcasMedidor(m: m, guias: g) }
        }
        .aspectRatio(m.medidor == .onda ? 1.55 : 1, contentMode: .fit)
        .frame(maxWidth: .infinity, maxHeight: m.medidor == .onda ? nil : 200)
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .accessibilityElement()
        .accessibilityLabel(m.medidor == .onda ? "Forma de onda" : "Vectorscopio")
    }
}

private struct MarcasMedidor: View {
    let m: Modelo
    let guias: GuiasMedidores

    var body: some View {
        let onda = m.medidor == .onda, lectura = m.lectura
        Canvas { ctx, t in
            let en: ([Double]) -> CGPoint = { CGPoint(x: $0[0] * t.width, y: $0[1] * t.height) }
            let fino = GraphicsContext.Shading.color(.white.opacity(0.18))
            if onda {
                for y in [0.25, 0.5, 0.75] {
                    ctx.stroke(Path { $0.move(to: CGPoint(x: 0, y: y * t.height)); $0.addLine(to: CGPoint(x: t.width, y: y * t.height)) }, with: fino, lineWidth: 0.5)
                }
            } else {
                ctx.stroke(Path { $0.move(to: en([0.5, 0.5])); $0.addLine(to: en(guias.piel)) }, with: .color(.white.opacity(0.45)), lineWidth: 0.7)
                for c in guias.colores {
                    let p = en(c.en)
                    ctx.stroke(Path(CGRect(x: p.x - 4, y: p.y - 4, width: 8, height: 8)), with: .color(.white.opacity(0.45)), lineWidth: 0.7)
                    ctx.draw(Text(c.nombre).font(.system(size: 9)).foregroundStyle(.white.opacity(0.6)), at: CGPoint(x: p.x + (p.x < t.width / 2 ? 11 : -11), y: p.y))
                }
            }
            guard case let .valores(v, x)? = lectura else { return }
            for p in onda ? guias.enLaOnda(x: x, srgb: v.punto.srgb).map({ CGPoint(x: $0.x * t.width, y: $0.y * t.height) }) : [en(v.punto.vector)] {
                let aro = Path(ellipseIn: CGRect(x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7))
                ctx.stroke(aro, with: .color(.black.opacity(0.8)), lineWidth: 3)
                ctx.stroke(aro, with: .color(.white), lineWidth: 1.2)
            }
        }
        .allowsHitTesting(false)
    }
}

/// El histograma en L*a*b* (T095): la luz, del verde al magenta y del azul al amarillo, con la raya del gris y lo que hay bajo el puntero.
struct DibujoLab: View {
    let m: Modelo
    /// De izquierda a derecha, el color que mide cada franja.
    static let colores: [[Color]] = [
        [Color(.sRGB, white: 0.35), Color(.sRGB, white: 0.95)],
        [Color(.sRGB, red: 0, green: 0.72, blue: 0.55), Color(.sRGB, white: 0.62), Color(.sRGB, red: 0.95, green: 0.25, blue: 0.62)],
        [Color(.sRGB, red: 0.25, green: 0.5, blue: 1), Color(.sRGB, white: 0.62), Color(.sRGB, red: 0.95, green: 0.78, blue: 0.15)],
    ]

    var body: some View {
        let h = m.histogramaLab, lectura = m.lectura
        Canvas { ctx, t in
            let hueco = 4.0, alto = (t.height - 2 * hueco) / 3
            for i in 0..<3 {
                let caja = CGRect(x: 0, y: Double(i) * (alto + hueco), width: t.width, height: alto)
                ctx.fill(Path(caja), with: .color(Color(.sRGB, white: 0.1)))
                guard let b = h?.bandas[i] else { continue }
                var curva = Path()
                curva.move(to: CGPoint(x: 0, y: caja.maxY))
                for (k, v) in b.alturas.enumerated() {
                    curva.addLine(to: CGPoint(x: b.sitio(Double(b.rango.lowerBound + k)) * t.width, y: caja.maxY - v * (alto - 2)))
                }
                curva.addLine(to: CGPoint(x: t.width, y: caja.maxY))
                curva.closeSubpath()
                ctx.fill(curva, with: .linearGradient(Gradient(colors: Self.colores[i]), startPoint: caja.origin, endPoint: CGPoint(x: t.width, y: caja.minY)))
                let raya = { (v: Double) in Path { let x = b.sitio(v) * t.width; $0.move(to: CGPoint(x: x, y: caja.minY)); $0.addLine(to: CGPoint(x: x, y: caja.maxY)) } }
                if i > 0 { ctx.stroke(raya(0), with: .color(.white.opacity(0.45)), lineWidth: 0.7) }
                if case let .valores(v, _)? = lectura {
                    ctx.stroke(raya(v.punto.lab[i]), with: .color(.black.opacity(0.8)), lineWidth: 3)
                    ctx.stroke(raya(v.punto.lab[i]), with: .color(.white), lineWidth: 1.2)
                }
                ctx.draw(Text(b.nombre).font(.system(size: 9)).foregroundStyle(.white.opacity(0.7)), at: CGPoint(x: 10, y: caja.minY + 8))
            }
        }
        .frame(height: 140)
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .accessibilityElement()
        .accessibilityLabel("Histograma en L*a*b*")
    }
}

/// Lo que hay bajo el puntero. Siempre las mismas líneas, haya o no lectura: si no, el inspector saltaría al entrar en la foto.
struct LineaLectura: View {
    let m: Modelo

    var body: some View {
        let negativo = m.materialRevelado?.hasPrefix("negative") == true
        VStack(alignment: .leading, spacing: 2) {
            switch m.lectura {
            case let .valores(v, _)?:
                Text(v.rgb).accessibilityLabel("Bajo el puntero: \(v.rgb)")
                Text(v.lab)
                if negativo { densidad(v.densidad) }
            case let .nota(t)?:
                Text(t).font(.caption).foregroundStyle(.secondary).lineLimit(2, reservesSpace: true)
                if negativo { Text(" ") }
            case nil:
                Text("Pasa el puntero por la foto para leerla.").font(.caption).foregroundStyle(.secondary).lineLimit(2, reservesSpace: true)
                if negativo { Text(" ") }
            }
        }
        .font(.caption.monospacedDigit())
        .help("La media de 3 × 3 píxeles de lo que se ve, en sRGB de 0 a 255 y en L* a* b*."
              + (negativo ? " La densidad es la del negativo, por canal, sobre la de la película sin exponer: no cambia con los ajustes de la foto." : ""))
    }

    @ViewBuilder private func densidad(_ d: LecturaPunto.Densidad?) -> some View {
        if let d {
            Text("Densidad  \(d.valores)" + (d.sinImagen ? "  sin imagen" : "")).foregroundStyle(d.sinImagen ? Tema.cedro : .primary)
        } else {
            Text("Densidad: no se ve la película sin exponer; elige la base.").foregroundStyle(.secondary)
        }
    }
}
