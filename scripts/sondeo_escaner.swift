// Sondeo de sólo lectura del Epson V100 (T040): abre el aparato con IOUSBHost y lee sus descriptores (USB, capítulo 9).
// No configura nada ni escribe en ningún endpoint. Uso:
//   swiftc -O -o /tmp/sondeo scripts/sondeo_escaner.swift && /tmp/sondeo
import Foundation
import IOKit
import IOUSBHost

let m = IOServiceMatching("IOUSBHostDevice") as NSMutableDictionary
m["idVendor"] = 0x04b8
m["idProduct"] = 0x012d
let svc = IOServiceGetMatchingService(kIOMainPortDefault, m)
guard svc != 0 else { print("no está el 04b8:012d"); exit(1) }
defer { IOObjectRelease(svc) }
do {
    let d = try IOUSBHostDevice(__ioService: svc, options: [], queue: nil, interestHandler: nil)
    defer { d.destroy() }
    if let dd = d.deviceDescriptor?.pointee {
        print(String(format: "dispositivo: bcdUSB %04x clase %02x/%02x/%02x ep0 %d vid %04x pid %04x bcdDevice %04x configuraciones %d",
                     dd.bcdUSB, dd.bDeviceClass, dd.bDeviceSubClass, dd.bDeviceProtocol, dd.bMaxPacketSize0,
                     dd.idVendor, dd.idProduct, dd.bcdDevice, dd.bNumConfigurations))
    }
    let cd = try d.configurationDescriptor(with: 0)
    let c = cd.pointee
    print(String(format: "configuración: valor %d interfaces %d atributos %02x potencia %d mA largo %d",
                 c.bConfigurationValue, c.bNumInterfaces, c.bmAttributes, Int(c.MaxPower) * 2, c.wTotalLength))
    let bytes = UnsafeRawBufferPointer(start: UnsafeRawPointer(cd), count: Int(c.wTotalLength))
    print("bytes:", bytes.map { String(format: "%02x", $0) }.joined(separator: " "))
    var ifz: UnsafePointer<IOUSBInterfaceDescriptor>? = IOUSBGetNextInterfaceDescriptor(cd, nil)
    while let i = ifz {
        let iv = i.pointee
        print(String(format: "  interfaz %d alt %d clase %02x/%02x/%02x endpoints %d",
                     iv.bInterfaceNumber, iv.bAlternateSetting, iv.bInterfaceClass, iv.bInterfaceSubClass,
                     iv.bInterfaceProtocol, iv.bNumEndpoints))
        var ep: UnsafePointer<IOUSBEndpointDescriptor>? = IOUSBGetNextEndpointDescriptor(cd, i, nil)
        while let e = ep {
            let ev = e.pointee
            let tipos = ["control", "isócrono", "bulk", "interrupción"]
            print(String(format: "    endpoint %02x %@ máx %d intervalo %d", ev.bEndpointAddress,
                         tipos[Int(ev.bmAttributes & 3)], ev.wMaxPacketSize, ev.bInterval))
            ep = IOUSBGetNextEndpointDescriptor(cd, i, UnsafeRawPointer(e).assumingMemoryBound(to: IOUSBDescriptorHeader.self))
        }
        ifz = IOUSBGetNextInterfaceDescriptor(cd, UnsafeRawPointer(i).assumingMemoryBound(to: IOUSBDescriptorHeader.self))
    }
} catch {
    print("error:", error)
    exit(2)
}
