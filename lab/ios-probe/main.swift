import UIKit

@_silgen_name("fb_ios_probe_json")
func fb_ios_probe_json(_ buf: UnsafeMutablePointer<CChar>, _ cap: Int) -> Int32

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
        label.text = "rc=\(rc)\n\(text)"
        window.backgroundColor = .black
        window.addSubview(label)
        window.makeKeyAndVisible()
        self.window = window
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(ProbeDelegate.self))
