import UIKit

@_silgen_name("fb_ios_ping")
func fb_ios_ping(_ buf: UnsafeMutablePointer<CChar>, _ cap: Int) -> Int32

@_silgen_name("fb_ios_probe_json")
func fb_ios_probe_json(_ buf: UnsafeMutablePointer<CChar>, _ cap: Int) -> Int32

@_silgen_name("fb_ios_pixels")
func fb_ios_pixels(_ out: UnsafeMutablePointer<UInt8>, _ cap: Int, _ width: UnsafeMutablePointer<UInt32>, _ height: UnsafeMutablePointer<UInt32>) -> Int32

@_silgen_name("fb_ios_metal")
func fb_ios_metal(_ buf: UnsafeMutablePointer<CChar>, _ cap: Int) -> Int32

let logPath = "/tmp/fb-probe-5.log"

func mark(_ line: String) {
    let text = "\(line)\n"
    guard let data = text.data(using: .utf8) else { return }
    if FileManager.default.fileExists(atPath: logPath),
       let handle = FileHandle(forWritingAtPath: logPath) {
        handle.seekToEndOfFile()
        handle.write(data)
        try? handle.close()
    } else {
        FileManager.default.createFile(atPath: logPath, contents: data)
    }
}

func cStringCall(_ body: (UnsafeMutablePointer<CChar>, Int) -> Int32) -> (Int32, String) {
    var storage = [CChar](repeating: 0, count: 512)
    let rc = storage.withUnsafeMutableBufferPointer { raw in
        body(raw.baseAddress!, raw.count)
    }
    return (rc, String(cString: storage))
}

final class ProbeDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        mark("lifecycle did_finish build=5")
        return true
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
        mark("scene will_connect")
        let window = UIWindow(windowScene: windowScene)
        let root = ProbeController()
        window.rootViewController = root
        window.makeKeyAndVisible()
        self.window = window
        mark("scene window_visible bounds=\(window.bounds.size)")
    }
}

final class ProbeController: UIViewController {
    let status = UILabel()
    let pattern = UIImageView()

    override func viewDidLoad() {
        super.viewDidLoad()
        mark("control_a start")
        view.backgroundColor = .black
        let plate = UIView(frame: CGRect(x: 24, y: 80, width: 280, height: 200))
        plate.backgroundColor = UIColor(red: 1, green: 0, blue: 0, alpha: 1)
        let corner = UIView(frame: CGRect(x: 180, y: 100, width: 100, height: 100))
        corner.backgroundColor = UIColor(red: 0, green: 0, blue: 1, alpha: 1)
        plate.addSubview(corner)
        view.addSubview(plate)
        status.frame = CGRect(x: 24, y: 300, width: view.bounds.width - 48, height: 160)
        status.numberOfLines = 0
        status.textColor = .white
        status.font = UIFont.monospacedSystemFont(ofSize: 14, weight: .regular)
        status.text = "CONTROL-A uikit-only"
        view.addSubview(status)
        pattern.frame = CGRect(x: 24, y: 470, width: 336, height: 240)
        pattern.layer.magnificationFilter = .nearest
        pattern.backgroundColor = .darkGray
        view.addSubview(pattern)
        let stack = UIStackView()
        stack.axis = .horizontal
        stack.frame = CGRect(x: 24, y: 730, width: 320, height: 44)
        stack.spacing = 8
        stack.distribution = .fillEqually
        for (title, action) in [
            ("B", #selector(runB)),
            ("C", #selector(runC)),
            ("D", #selector(runD)),
            ("E", #selector(runE)),
        ] {
            let button = UIButton(type: .system)
            button.setTitle(title, for: .normal)
            button.backgroundColor = .white
            button.addTarget(self, action: action, for: .touchUpInside)
            stack.addArrangedSubview(button)
        }
        view.addSubview(stack)
        mark("control_a attached plate=280x200 image_view=336x240")
    }

    @objc func runB() {
        mark("control_b start")
        var bytes = [UInt8](repeating: 0, count: 7 * 5 * 4)
        func put(_ x: Int, _ y: Int, _ px: [UInt8]) {
            let i = (y * 7 + x) * 4
            bytes.replaceSubrange(i..<(i + 4), with: px)
        }
        put(0, 0, [255, 0, 0, 255])
        put(6, 0, [0, 255, 0, 255])
        put(0, 4, [0, 0, 255, 255])
        put(6, 4, [255, 255, 0, 255])
        put(3, 2, [5, 0, 0, 255])
        if let image = bgraImage(bytes, width: 7, height: 5) {
            pattern.image = image
            status.text = "CONTROL-B synthetic 7x5 frame_b=5"
            mark("control_b image_ok")
        } else {
            status.text = "CONTROL-B image_failed"
            mark("control_b image_failed")
        }
    }

    @objc func runC() {
        mark("control_c start")
        let (rc, text) = cStringCall(fb_ios_ping)
        status.text = "CONTROL-C rc=\(rc) \(text)"
        mark("control_c done rc=\(rc) \(text)")
    }

    @objc func runD() {
        mark("control_d start")
        var px = [UInt8](repeating: 0, count: 7 * 5 * 4)
        var w: UInt32 = 0
        var h: UInt32 = 0
        let rc = px.withUnsafeMutableBufferPointer { raw in
            fb_ios_pixels(raw.baseAddress!, raw.count, &w, &h)
        }
        let (_, meta) = cStringCall(fb_ios_probe_json)
        mark("control_d pixels rc=\(rc) w=\(w) h=\(h) \(meta)")
        if rc == 0, let image = bgraImage(px, width: Int(w), height: Int(h)) {
            pattern.image = image
            status.text = "CONTROL-D \(meta)"
            mark("control_d image_ok")
        } else {
            status.text = "CONTROL-D image_failed rc=\(rc)"
            mark("control_d image_failed")
        }
    }

    @objc func runE() {
        mark("control_e start")
        let (rc, text) = cStringCall(fb_ios_metal)
        status.text = "CONTROL-E rc=\(rc) \(text)"
        mark("control_e done rc=\(rc) \(text)")
    }
}

func bgraImage(_ bytes: [UInt8], width: Int, height: Int) -> UIImage? {
    let data = Data(bytes)
    guard let provider = CGDataProvider(data: data as CFData) else { return nil }
    let info = CGBitmapInfo.byteOrder32Little.union(
        CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue)
    )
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
