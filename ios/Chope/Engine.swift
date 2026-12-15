import Foundation
import JavaScriptCore
import VideoToolbox

/// Python + yt-dlp, embarqués dans l'app. Tous les appels passent par une file série :
/// le démarrage (lent, une seule fois) est donc toujours fini avant la première requête.
final class Engine {
    static let shared = Engine()

    /// Messages de yt-dlp (progression, fin, erreur…), reçus sur le fil principal.
    var onEvent: (([String: Any]) -> Void)?

    private let queue = DispatchQueue(label: "chope.python")
    private var startError: String?

    private init() {}

    /// Démarre Python en arrière-plan (sans attendre).
    func start() {
        queue.async { self.boot() }
    }

    /// Envoie une requête à `chope_ios.call` (sans attendre la réponse).
    func send(_ request: [String: Any]) {
        queue.async {
            let id = request["id"] as? String ?? ""
            if let e = self.startError {
                self.deliver(["id": id, "type": "error", "message": "Le moteur n'a pas pu démarrer : \(e)"])
                return
            }
            let reply = self.call(request)
            if reply["ok"] as? Bool != true {
                let e = reply["error"] as? String ?? "erreur inconnue"
                self.deliver(["id": id, "type": "error", "message": "Erreur interne : \(e)"])
            }
        }
    }

    private func boot() {
        let res = Bundle.main.resourcePath!
        if let err = chope_python_start("\(res)/python", "\(res)/app", "\(res)/app_packages") {
            startError = String(cString: err)
            free(err)
            NSLog("Chope : démarrage de Python impossible : %@", startError!)
            return
        }
        let reply = call([
            "op": "setup",
            "emit": unsafeBitCast(emitCallback, to: Int.self),
            "run_js": unsafeBitCast(runJSCallback, to: Int.self),
            "free": unsafeBitCast(freeCallback, to: Int.self),
            "data_dir": Paths.engine.path,
            "av1": VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1),
        ])
        if reply["ok"] as? Bool == true {
            NSLog("Chope : yt-dlp %@ prêt", reply["version"] as? String ?? "?")
        } else {
            startError = reply["error"] as? String ?? "configuration"
        }
    }

    private func call(_ request: [String: Any]) -> [String: Any] {
        guard let data = try? JSONSerialization.data(withJSONObject: request),
              let json = String(data: data, encoding: .utf8) else { return ["ok": false, "error": "requête"] }
        guard let out = chope_python_call(json) else { return ["ok": false, "error": "réponse vide"] }
        defer { free(out) }
        let text = String(cString: out)
        return (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any] ?? ["ok": false, "error": text]
    }

    fileprivate func deliver(_ event: [String: Any]) {
        DispatchQueue.main.async { self.onEvent?(event) }
    }
}

// MARK: - Fonctions C appelées par Python (ctypes)

/// Un message JSON de Python.
private let emitCallback: @convention(c) (UnsafePointer<CChar>?) -> Void = { text in
    guard let text,
          let event = (try? JSONSerialization.jsonObject(with: Data(String(cString: text).utf8))) as? [String: Any]
    else { return }
    Engine.shared.deliver(event)
}

/// Exécute un script avec JavaScriptCore et renvoie ce qu'il a écrit avec console.log
/// (à libérer par `freeCallback`). C'est ainsi que yt-dlp résout les défis de YouTube.
private let runJSCallback: @convention(c) (UnsafePointer<CChar>?) -> UnsafeMutableRawPointer? = { source in
    guard let source else { return nil }
    let output = JavaScript.run(String(cString: source))
    return UnsafeMutableRawPointer(strdup(output))
}

private let freeCallback: @convention(c) (UnsafeMutableRawPointer?) -> Void = { pointer in
    free(pointer)
}

enum JavaScript {
    static func run(_ source: String) -> String {
        guard let context = JSContext() else { return "" }
        var output = ""
        var failure: String?
        context.exceptionHandler = { _, exception in failure = exception?.toString() }
        let log: @convention(block) () -> Void = {
            let line = (JSContext.currentArguments() ?? []).map { "\($0)" }.joined(separator: " ")
            output += line + "\n"
        }
        let ignore: @convention(block) () -> Void = {}
        let console = JSValue(newObjectIn: context)!
        console.setObject(log, forKeyedSubscript: "log" as NSString)
        console.setObject(ignore, forKeyedSubscript: "warn" as NSString)
        console.setObject(ignore, forKeyedSubscript: "error" as NSString)
        console.setObject(ignore, forKeyedSubscript: "debug" as NSString)
        context.setObject(console, forKeyedSubscript: "console" as NSString)
        context.evaluateScript(source)
        if let failure, output.isEmpty {
            // Même forme que la réponse d'erreur du script de yt-dlp.
            let data = try? JSONSerialization.data(withJSONObject: ["type": "error", "error": "JavaScriptCore : \(failure)"])
            return data.flatMap { String(data: $0, encoding: .utf8) } ?? ""
        }
        return output
    }
}
