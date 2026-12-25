import CedarDesignSystem
import CedarKit
import SwiftUI

/// Histograma RGB (exacto, a resolución completa) y de luminancia L*, con el original detrás como referencia y los
/// avisos de recorte separados por origen (§7.3): lo perdido al escanear frente a lo que recorta el revelado.
struct VistaHistograma: View {
    var h: Histograma?
    var original: Histograma?
    /// Qué es `original`: «Original» en 0.1, «Antes» en 0.2 (el revelado por defecto).
    var nombreAntes = "Original"
    /// Sin la gráfica, sólo los avisos de recorte: su sitio lo ocupa otro medidor (T086).
    var conGrafica = true

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if conGrafica { grafica }
            if let h {
                let o = h.recorteOriginal, r = h.recorteRevelado
                filaRecorte("Original", o.sombras, o.luces, color: .purple, ayuda: "Recortado ya en el fichero: no se puede recuperar.")
                filaRecorte("Revelado", r.sombras, r.luces, color: .orange, ayuda: "Lo recortan los ajustes: se recupera deshaciéndolos.")
                if conGrafica {
                    Text("Línea blanca: luminancia L*. Discontinua: la del \(nombreAntes == "Antes" ? "«antes»" : "original").")
                        .font(.caption2).foregroundStyle(.secondary)
                }
            }
        }
    }

    private var grafica: some View {
        Canvas { ctx, size in
            guard let h else { return }
            let escala: (Int) -> Double = { sqrt(Double($0)) }
            let maximo = max(1, (h.rgb.flatMap { $0.dropFirst().dropLast() } + h.luma.dropFirst().dropLast())
                .map(escala).max() ?? 1)
            func curva(_ v: [Int], cerrada: Bool) -> Path {
                var p = Path()
                let n = Double(v.count - 1)
                p.move(to: CGPoint(x: 0, y: size.height))
                for (i, c) in v.enumerated() {
                    p.addLine(to: CGPoint(x: Double(i) / n * size.width,
                                          y: size.height - min(escala(c) / maximo, 1) * size.height))
                }
                if cerrada { p.addLine(to: CGPoint(x: size.width, y: size.height)); p.closeSubpath() }
                return p
            }
            if h.channels == 3 {
                ctx.blendMode = .plusLighter
                for (i, c) in [Color.red, .green, .blue].enumerated() {
                    ctx.fill(curva(h.rgb[i], cerrada: true), with: .color(c.opacity(0.55)))
                }
                ctx.blendMode = .normal
            } else {
                ctx.fill(curva(h.rgb[0], cerrada: true), with: .color(.gray.opacity(0.6)))
            }
            if let o = original {
                ctx.stroke(curva(o.luma, cerrada: false), with: .color(.white.opacity(0.35)),
                           style: StrokeStyle(lineWidth: 1, dash: [3, 3]))
            }
            ctx.stroke(curva(h.luma, cerrada: false), with: .color(.white.opacity(0.9)), lineWidth: 1.2)
        }
        .frame(height: 110)
        .background(Color(.sRGB, white: 0.1))
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .accessibilityLabel("Histograma")
    }

    private func filaRecorte(_ t: String, _ sombras: Double, _ luces: Double, color: Color, ayuda: String) -> some View {
        HStack(spacing: 6) {
            Circle().fill(sombras + luces > 0 ? color : Color.secondary.opacity(0.3)).frame(width: 7, height: 7)
            Text(t).font(.caption)
            Spacer()
            Text("sombras \(porcentaje(sombras)) · luces \(porcentaje(luces))")
                .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
        }
        .help(ayuda)
    }

    private func porcentaje(_ f: Double) -> String {
        f == 0 ? "0 %" : f < 0.001 ? "<0,1 %" : String(format: "%.1f %%", f * 100).replacingOccurrences(of: ".", with: ",")
    }
}
