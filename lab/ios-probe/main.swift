import UIKit

@_silgen_name("fb_ios_probe_json")
func fb_ios_probe_json(_ buf: UnsafeMutablePointer<CChar>, _ cap: Int) -> Int32

@_silgen_name("fb_ios_pixels")
func fb_ios_pixels(_ out: UnsafeMutablePointer<UInt8>, _ cap: Int, _ width: UnsafeMutablePointer<UInt32>, _ height: UnsafeMutablePointer<UInt32>) -> Int32

final class ProbeDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        true
    }
}

@objc(ProbeSceneDelegate)
final class ProbeSceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: windowScene)
        let label = UILabel(frame: window.bounds.insetBy(dx: 24, dy: 48))
        label.numberOfLines = 0
        label.textColor = .white
        label.backgroundColor = .black
        label.font = UIFont.monospacedSystemFont(ofSize: 18, weight: .regular)
        var storage = [CChar](repeating: 0, count: 1024)
        let rc = storage.withUnsafeMutableBufferPointer { raw in
            fb_ios_probe_json(raw.baseAddress!, raw.count)
        }
        let text = String(cString: storage)
        label.text = "UIKit copy of IOSurface bytes. Not a panel present.\nrc=\(rc)\n\(text)"
        var px = [UInt8](repeating: 0, count: 7 * 5 * 4)
        var pw: UInt32 = 0
        var ph: UInt32 = 0
        let prc = px.withUnsafeMutableBufferPointer { raw in
            fb_ios_pixels(raw.baseAddress!, raw.count, &pw, &ph)
        }
        if prc == 0, let image = bgraImage(px, width: Int(pw), height: Int(ph)) {
            let view = UIImageView(image: image)
            view.frame = CGRect(x: 24, y: 80, width: CGFloat(pw) * 36, height: CGFloat(ph) * 36)
            view.layer.magnificationFilter = .nearest
            view.layer.borderWidth = 2
            view.layer.borderColor = UIColor.white.cgColor
            window.addSubview(view)
        }
        window.backgroundColor = .black
        window.addSubview(label)
        window.makeKeyAndVisible()
        self.window = window
    }
}

func bgraImage(_ bytes: [UInt8], width: Int, height: Int) -> UIImage? {
    let data = Data(bytes)
    guard let provider = CGDataProvider(data: data as CFData) else { return nil }
    let info = CGBitmapInfo.byteOrder32Little.union(CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue))
    guard let cg = CGImage(
        width: width,
        height: height,
        bitsPerComponent: 8,
        bitsPerPixel: 32,
        bytesPerRow: width * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: info,
        provider: provider,
        decode: nil,
        shouldInterpolate: false,
        intent: .defaultIntent
    ) else { return nil }
    return UIImage(cgImage: cg)
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(ProbeDelegate.self))
