import Accelerate
import CoreGraphics
import Foundation
import IOSurface
import ObjectiveC

/// Una vista del motor lista para ser el contenido de una capa (T036, 22-dic): una `IOSurface` BGRA con su espacio de color.
/// Core Animation la compone tal cual y la GPU convierte el color; a una `CGImage` en RGBX con perfil ICC no la acepta, y la
/// repinta con CoreGraphics en el hilo principal al confirmar cada fotograma (`CA::Render::create_image_by_rendering`: el 36 %
/// del tiempo de ese hilo durante A8, y 20 ms de espera por vista).
///
/// Va asociada a su `CGImage`, y vive lo que ella: el resto de la app sigue usando la imagen, y si no hay superficie (una vista
/// de un canal, o sin memoria), la capa recibe la imagen, que da lo mismo y tarda más.
public enum SuperficieVista {
    private nonisolated(unsafe) static var clave: UInt8 = 0

    /// La de esta imagen, si se preparó.
    public static func de(_ img: CGImage) -> IOSurface? { objc_getAssociatedObject(img, &clave) as? IOSurface }

    /// La crea con los píxeles RGBX de 8 bits de `datos`. Fuera del hilo principal: copia la imagen entera.
    static func preparar(_ img: CGImage, datos: UnsafePointer<UInt8>, espacio: CGColorSpace) {
        guard img.bitsPerComponent == 8, img.bitsPerPixel == 32, espacio.model == .rgb, let perfil = espacio.copyPropertyList(),
              let s = IOSurface(properties: [.width: img.width, .height: img.height, .bytesPerElement: 4,
                                             .pixelFormat: 0x4247_5241 /* 'BGRA' */])
        else { return }
        s.lock(options: [], seed: nil)
        var o = vImage_Buffer(data: UnsafeMutableRawPointer(mutating: datos), height: vImagePixelCount(img.height),
                              width: vImagePixelCount(img.width), rowBytes: img.bytesPerRow)
        var d = vImage_Buffer(data: s.baseAddress, height: o.height, width: o.width, rowBytes: s.bytesPerRow)
        let e = vImagePermuteChannels_ARGB8888(&o, &d, [2, 1, 0, 3], vImage_Flags(kvImageNoFlags))
        s.unlock(options: [], seed: nil)
        guard e == kvImageNoError else { return }
        IOSurfaceSetValue(unsafeBitCast(s, to: IOSurfaceRef.self), kIOSurfaceColorSpace, perfil)
        objc_setAssociatedObject(img, &clave, s, .OBJC_ASSOCIATION_RETAIN)
    }
}
