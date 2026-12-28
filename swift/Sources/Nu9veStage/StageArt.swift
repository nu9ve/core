#if os(macOS)
import CoreGraphics
import Foundation
import ImageIO

/// The layers of a scene, from the same files as windows/Nu9ve.Stage.
public enum StageArt {
    /// A layer from `name.jpg`, its color, and `name-alfa.png`, its cut: about a quarter of what one PNG takes for a
    /// picture with grain. Nil when either is missing.
    public static func layer(_ folder: URL, _ name: String) -> CGImage? {
        func read(_ file: String) -> CGImage? {
            CGImageSourceCreateWithURL(folder.appendingPathComponent(file) as CFURL, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
        }
        guard let color = read(name + ".jpg"), let cut = read(name + "-alfa.png"), let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: color.width, height: color.height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        let all = CGRect(x: 0, y: 0, width: color.width, height: color.height)
        context.draw(color, in: all)
        context.setBlendMode(.destinationIn)
        context.draw(cut, in: all)
        return context.makeImage()
    }
}
#endif
