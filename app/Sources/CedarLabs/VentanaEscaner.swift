import CedarKit
import SwiftUI
import CedarScanKit
import CedarScanUI

/// La ventana del escáner (B2, DT063): arriba, a qué carrete van los escaneos; debajo, la ventana de CedarScan entera (los
/// ajustes de Epson Scan, la vista previa con sus fotogramas y la barra de estado, que dice dónde entraron).
struct VentanaEscaner: View {
    @Bindable var m: Modelo

    var body: some View {
        Group {
            if let e = m.escaner {
                VStack(spacing: 0) {
                    CabeceraEscaner(m: m, e: e)
                    Divider()
                    ScanView(model: e)
                }
            } else {
                // Abierta sin pasar por `abrirEscaner` (al restaurar ventanas): se prepara aquí.
                ProgressView("Buscando el escáner…").task { _ = m.preparaEscaner() }
            }
        }
        .frame(minWidth: 900, minHeight: 620)
    }
}

private struct CabeceraEscaner: View {
    @Bindable var m: Modelo
    @ObservedObject var e: AppModel

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "scanner").foregroundStyle(.secondary)
            Picker("Entran en", selection: $m.carreteEscaneo) {
                Text("Sueltas").tag(Int64?.none)
                ForEach(m.carretes) { c in Text(c.name).tag(Int64?.some(c.id)) }
            }
            .frame(maxWidth: 360)
            .disabled(e.phase == .busy)
            Button("Nuevo carrete…") { m.espacio = .studio; m.nuevoCarrete() }.disabled(e.phase == .busy)
            Spacer()
            Text("Película en bruto: CedarLabs la invierte al revelar.")
                .font(.callout).foregroundStyle(.secondary)
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
    }
}
