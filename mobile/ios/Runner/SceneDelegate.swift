import Flutter
import UIKit

class SceneDelegate: FlutterSceneDelegate {
    private var privacyCover: UIView?

    override func sceneWillResignActive(_ scene: UIScene) {
        super.sceneWillResignActive(scene)
        // The app switcher can snapshot a window before Flutter draws again.
        guard privacyCover == nil, let window = (scene as? UIWindowScene)?.keyWindow else { return }
        let cover = UIView(frame: window.bounds)
        cover.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        cover.backgroundColor = UIColor(red: 0.043, green: 0.094, blue: 0.145, alpha: 1)
        window.addSubview(cover)
        privacyCover = cover
    }

    override func sceneDidBecomeActive(_ scene: UIScene) {
        super.sceneDidBecomeActive(scene)
        privacyCover?.removeFromSuperview()
        privacyCover = nil
    }
}
