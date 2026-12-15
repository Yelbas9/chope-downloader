import AVFoundation
import Foundation
import UIKit

enum Paths {
    /// Les téléchargements : visibles dans l'app Fichiers (Sur mon iPhone › Chope).
    static let downloads = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    /// Réglages internes, historique, yt-dlp mis à jour.
    static let engine: URL = {
        let d = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Chope", isDirectory: true)
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        return d
    }()
    /// Morceaux en cours (vidéo et son séparés), effacés à la fin.
    static func work(_ id: String) -> URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("work/\(id)", isDirectory: true)
    }
    static let history = engine.appendingPathComponent("historique.json")
}

enum Kind: String { case video, audio }

enum Status: Equatable {
    case preparing(String)
    case downloading(percent: Double, speed: String, eta: String)
    case assembling
    case done(URL)
    case failed(String)
}

struct Job: Identifiable {
    let id: String
    let url: String
    let kind: Kind
    let height: Int?
    var title: String
    var status: Status
    /// Fichier gardé au format d'origine, que l'iPhone ne sait pas lire.
    var warning: String?
}

/// Même contenu que l'historique du PC (`file` : nom du fichier dans Documents, car le
/// chemin complet de l'app change d'une installation à l'autre).
struct HistoryEntry: Codable, Identifiable, Equatable {
    var id: String { file + date }
    let title: String
    let url: String
    let kind: String
    let file: String
    let date: String

    var fileURL: URL { Paths.downloads.appendingPathComponent(file) }
}

/// Lien collé → adresse complète, ou nil si ce n'est pas un lien (comme sur PC).
func normalizeURL(_ s: String) -> String? {
    let s = s.trimmingCharacters(in: .whitespacesAndNewlines)
    if s.hasPrefix("http://") || s.hasPrefix("https://") { return s }
    if s.hasPrefix("www.") { return "https://\(s)" }
    return nil
}

/// Choix de la résolution en cours (réglage « Me demander la résolution »).
enum Analysis: Equatable {
    case running(id: String, url: String)
    case ready(url: String, title: String, heights: [Int])
}

@MainActor
final class Store: ObservableObject {
    @Published var jobs: [Job] = []
    @Published var history: [HistoryEntry] = []
    @Published var analysis: Analysis?
    @Published var message: String?

    private var background: [String: UIBackgroundTaskIdentifier] = [:]
    /// Vidéo et son qui ne s'assemblent pas, gardés le temps de chercher une version compatible.
    private var originals: [String: (files: [URL], base: String)] = [:]

    init() {
        // Morceaux laissés par une app fermée en plein téléchargement.
        try? FileManager.default.removeItem(at: Paths.work("").deletingLastPathComponent())
        history = Self.loadHistory()
        Engine.shared.onEvent = { [weak self] event in
            MainActor.assumeIsolated { self?.handle(event) }
        }
        Engine.shared.start()
        #if DEBUG
        // Essais dans le simulateur : SIMCTL_CHILD_CHOPE_OPEN="chope://video?url=… chope://audio?url=…"
        for link in (ProcessInfo.processInfo.environment["CHOPE_OPEN"] ?? "").split(separator: " ") {
            if let url = URL(string: String(link)) { open(url) }
        }
        #endif
    }

    // MARK: Actions

    func tap(_ kind: Kind, link: String, askResolution: Bool) -> Bool {
        guard let url = normalizeURL(link) else {
            message = "Colle d'abord un lien (il doit commencer par http:// ou https://)."
            return false
        }
        message = nil
        if kind == .video && askResolution {
            let id = UUID().uuidString
            analysis = .running(id: id, url: url)
            Engine.shared.send(["op": "analyze", "id": id, "url": url])
        } else {
            start(kind, url: url, height: nil)
        }
        return true
    }

    func start(_ kind: Kind, url: String, height: Int?) {
        let id = UUID().uuidString
        jobs.insert(Job(id: id, url: url, kind: kind, height: height, title: url, status: .preparing("Démarrage…")),
                    at: 0)
        let work = Paths.work(id)
        try? FileManager.default.createDirectory(at: work, withIntermediateDirectories: true)
        // iOS met l'app en pause dès qu'on la quitte : on demande un délai pour finir.
        background[id] = UIApplication.shared.beginBackgroundTask(withName: "Téléchargement") { [weak self] in
            self?.endBackground(id)
        }
        updateIdleTimer()
        var request: [String: Any] = ["op": "start", "id": id, "url": url, "kind": kind.rawValue, "work_dir": work.path]
        if let height { request["height"] = height }
        Engine.shared.send(request)
    }

    /// `chope://video?url=…` ou `chope://audio?url=…` : téléchargement direct
    /// (depuis un raccourci de l'app Raccourcis, dans le menu Partager).
    func open(_ link: URL) {
        guard link.scheme == "chope", let kind = Kind(rawValue: link.host ?? ""),
              let raw = URLComponents(url: link, resolvingAgainstBaseURL: false)?
                  .queryItems?.first(where: { $0.name == "url" })?.value,
              let url = normalizeURL(raw) else { return }
        start(kind, url: url, height: nil)
    }

    func remove(_ job: Job) {
        jobs.removeAll { $0.id == job.id }
    }

    // MARK: Messages de yt-dlp

    private func handle(_ e: [String: Any]) {
        let id = e["id"] as? String ?? ""
        let type = e["type"] as? String ?? ""

        if case .running(let aid, let url) = analysis, aid == id {
            if type == "analyzed" {
                analysis = .ready(url: url, title: e["title"] as? String ?? url, heights: e["heights"] as? [Int] ?? [])
            } else if type == "error" {
                analysis = nil
                message = e["message"] as? String
            }
            return
        }
        guard let i = jobs.firstIndex(where: { $0.id == id }) else { return }
        switch type {
        case "status":
            jobs[i].status = .preparing(e["text"] as? String ?? "")
        case "title":
            jobs[i].title = e["title"] as? String ?? jobs[i].title
        case "progress":
            jobs[i].status = .downloading(percent: e["percent"] as? Double ?? 0,
                                          speed: e["speed"] as? String ?? "", eta: e["eta"] as? String ?? "")
        case "downloaded":
            jobs[i].title = e["title"] as? String ?? jobs[i].title
            jobs[i].status = .assembling
            let job = jobs[i]
            Task { await self.finish(job, e) }
        case "error":
            if let kept = originals.removeValue(forKey: id) {
                // Pas de version compatible : dernier recours, l'original tel quel.
                do {
                    let (out, warning) = try Media.keep(kept.files, base: kept.base)
                    record(jobs[i], out, warning: warning)
                } catch {
                    fail(id, e["message"] as? String ?? "Le téléchargement a échoué.")
                }
            } else {
                fail(id, e["message"] as? String ?? "Le téléchargement a échoué.")
            }
        default:
            break
        }
    }

    /// Assemble vidéo et son si besoin, range le fichier dans Documents, note l'historique.
    private func finish(_ job: Job, _ e: [String: Any]) async {
        let files = (e["files"] as? [String] ?? []).map { URL(fileURLWithPath: $0) }
        let base = e["base"] as? String ?? job.id
        let hasVideo = e["video"] as? [Bool] ?? []
        let retried = originals[job.id] != nil
        do {
            let (out, warning) = try await Media.finish(files: files, hasVideo: hasVideo, kind: job.kind, base: base,
                                                        duration: e["duration"] as? Double, lastResort: retried)
            record(job, out, warning: warning)
        } catch where job.kind == .video && !retried {
            // Vidéo et son impossibles à assembler (ou fichier illisible) sans ffmpeg : on télécharge
            // à la place un seul MP4 qui contient déjà le son. L'original reste dans le dossier de travail.
            originals[job.id] = (files, base)
            set(job.id, .preparing("Recherche d'une version compatible…"))
            var request: [String: Any] = ["op": "start", "id": job.id, "url": job.url, "kind": job.kind.rawValue,
                                          "work_dir": Paths.work(job.id).path, "compat": true]
            if let h = job.height { request["height"] = h }
            Engine.shared.send(request)
        } catch {
            fail(job.id, "L'assemblage de la vidéo a échoué : \(error.localizedDescription)")
        }
    }

    /// Fichier rangé dans Documents : noté dans l'historique.
    private func record(_ job: Job, _ out: URL, warning: String?) {
        let entry = HistoryEntry(title: job.title, url: job.url, kind: job.kind.rawValue,
                                 file: out.lastPathComponent, date: Self.now())
        history.insert(entry, at: 0)
        Self.saveHistory(history)
        if let i = jobs.firstIndex(where: { $0.id == job.id }) { jobs[i].warning = warning }
        set(job.id, .done(out))
        cleanUp(job.id)
    }

    private func fail(_ id: String, _ message: String) {
        set(id, .failed(message))
        cleanUp(id)
    }

    private func set(_ id: String, _ status: Status) {
        if let i = jobs.firstIndex(where: { $0.id == id }) { jobs[i].status = status }
    }

    private func cleanUp(_ id: String) {
        originals[id] = nil
        try? FileManager.default.removeItem(at: Paths.work(id))
        endBackground(id)
        updateIdleTimer()
    }

    private func endBackground(_ id: String) {
        if let t = background.removeValue(forKey: id) { UIApplication.shared.endBackgroundTask(t) }
    }

    /// L'écran reste allumé tant qu'un téléchargement tourne (sinon iOS le met en pause).
    private func updateIdleTimer() {
        UIApplication.shared.isIdleTimerDisabled = jobs.contains {
            switch $0.status {
            case .done, .failed: return false
            default: return true
            }
        }
    }

    // MARK: Historique

    static func loadHistory() -> [HistoryEntry] {
        guard let data = try? Data(contentsOf: Paths.history) else { return [] }
        if let list = try? JSONDecoder().decode([HistoryEntry].self, from: data) { return list }
        // Fichier abîmé : mis de côté, pas écrasé (comme sur PC).
        try? FileManager.default.moveItem(at: Paths.history,
                                          to: Paths.engine.appendingPathComponent("historique.abime.json"))
        return []
    }

    static func saveHistory(_ list: [HistoryEntry]) {
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .withoutEscapingSlashes]
        if let data = try? enc.encode(list) { try? data.write(to: Paths.history, options: .atomic) }
    }

    /// « jj/mm/aaaa hh:mm ».
    static func now() -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.dateFormat = "dd/MM/yyyy HH:mm"
        return f.string(from: Date())
    }
}

/// Fichiers téléchargés → fichier final dans Documents.
///
/// Sans ffmpeg sur iOS, AVFoundation réécrit le conteneur (sans réencoder) : il assemble la
/// vidéo et le son, et corrige les MP4 « DASH » de YouTube, dont il lit sinon une durée doublée.
enum Media {
    /// Conteneurs qu'AVFoundation sait lire.
    static let readable: Set<String> = ["mp4", "m4a", "m4v", "mov", "3gp"]

    /// Fichier final, et un avertissement s'il a dû être gardé dans un format que l'iPhone ne lit pas.
    /// Vidéo impossible à rendre lisible : erreur (l'app cherche alors une version compatible),
    /// sauf en dernier recours (`lastResort`), où elle est gardée telle quelle.
    static func finish(files: [URL], hasVideo: [Bool], kind: Kind, base: String, duration: Double?,
                       lastResort: Bool) async throws -> (URL, String?) {
        guard let first = files.first else { throw MediaError.missing }
        let readableFile = readable.contains(first.pathExtension.lowercased())
        if kind == .video {
            if files.count == 2 {
                return (try await compose([(first, .video), (files[1], .audio)], duration: duration,
                                          type: .mp4, ext: "mp4", base: base), nil)
            }
            if readableFile {
                let parts: [(URL, AVMediaType)] = [(first, .video), (first, .audio)]
                do {
                    return (try await compose(parts, duration: duration, type: .mp4, ext: "mp4", base: base), nil)
                } catch {
                    // Recopie impossible mais fichier lisible par l'iPhone : réencodé (plus long).
                    if (try? await AVURLAsset(url: first).load(.isPlayable)) == true,
                       let out = try? await compose(parts, duration: duration, type: .mp4, ext: "mp4", base: base,
                                                    preset: AVAssetExportPresetHighestQuality) {
                        return (out, nil)
                    }
                }
            }
            if !lastResort { throw MediaError.unreadable }
        } else if readableFile {
            // Son seul, ou piste son d'une vidéo quand le site n'a pas de son seul.
            return (try await compose([(first, .audio)], duration: duration, type: .m4a, ext: "m4a", base: base), nil)
        }
        return try keep([first], base: base)
    }

    /// Dernier recours (webm, flux que l'iPhone ne lit pas…) : fichiers rangés tels quels,
    /// vidéo et son séparés en deux fichiers. Rend le premier et l'avertissement à afficher.
    static func keep(_ files: [URL], base: String) throws -> (URL, String) {
        let out = destination(base, ext: files[0].pathExtension)
        try FileManager.default.moveItem(at: files[0], to: out)
        if files.count > 1 {
            try FileManager.default.moveItem(at: files[1], to: destination(base + " (son)", ext: files[1].pathExtension))
            return (out, "L'iPhone n'arrive pas à assembler cette vidéo et son son, et le site ne propose pas "
                        + "de version compatible : gardés tels quels, en deux fichiers (à ouvrir avec une app comme VLC).")
        }
        return (out, "Gardé au format d'origine (\(files[0].pathExtension)), que l'iPhone ne sait pas lire : "
                    + "à ouvrir avec une app comme VLC.")
    }

    /// Une piste de chaque (fichier, type), bornée à la durée annoncée par le site.
    static func compose(_ parts: [(URL, AVMediaType)], duration: Double?, type: AVFileType, ext: String,
                        base: String, preset: String = AVAssetExportPresetPassthrough) async throws -> URL {
        let comp = AVMutableComposition()
        // Les fichiers doivent rester ouverts jusqu'à la fin de l'exportation.
        var assets: [URL: AVURLAsset] = [:]
        for (url, mediaType) in parts {
            let asset = assets[url] ?? AVURLAsset(url: url)
            assets[url] = asset
            guard let track = try await asset.loadTracks(withMediaType: mediaType).first else {
                if mediaType == .audio && parts.count > 1 { continue }  // vidéo muette
                throw MediaError.missing
            }
            var range = try await track.load(.timeRange)
            if let d = duration, d > 0, range.duration.seconds > d + 1 {
                range.duration = CMTime(seconds: d + 0.5, preferredTimescale: 600)
            }
            let t = comp.addMutableTrack(withMediaType: mediaType, preferredTrackID: kCMPersistentTrackID_Invalid)!
            try t.insertTimeRange(range, of: track, at: .zero)
            if mediaType == .video { t.preferredTransform = try await track.load(.preferredTransform) }
        }
        defer { withExtendedLifetime(assets) {} }
        do {
            return try await export(comp, preset: preset, type: type, ext: ext, base: base)
        } catch where type == .m4a && preset == AVAssetExportPresetPassthrough {
            // Son que le M4A n'accepte pas tel quel (Opus…) : converti en AAC.
            return try await export(comp, preset: AVAssetExportPresetAppleM4A, type: type, ext: ext, base: base)
        }
    }

    /// Nom libre dans Documents (le précédent fichier du même nom est remplacé, comme sur PC).
    static func destination(_ base: String, ext: String) -> URL {
        let safe = base.replacingOccurrences(of: "/", with: "⁄")
        let url = Paths.downloads.appendingPathComponent(safe).appendingPathExtension(ext)
        try? FileManager.default.removeItem(at: url)
        return url
    }

    /// Exporte vers Documents ; en .mov si le format demandé n'accepte pas ces pistes.
    static func export(_ asset: AVAsset, preset: String, type: AVFileType, ext: String, base: String) async throws -> URL {
        guard let session = AVAssetExportSession(asset: asset, presetName: preset) else { throw MediaError.export(nil) }
        let supported = session.supportedFileTypes.contains(type)
        let out = destination(base, ext: supported ? ext : "mov")
        session.outputURL = out
        session.outputFileType = supported ? type : .mov
        session.shouldOptimizeForNetworkUse = true
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            session.exportAsynchronously { c.resume() }
        }
        guard session.status == .completed else {
            try? FileManager.default.removeItem(at: out)  // pas de fichier à moitié écrit dans Documents
            throw MediaError.export(session.error)
        }
        return out
    }

    enum MediaError: LocalizedError {
        case missing
        case unreadable
        case export(Error?)
        var errorDescription: String? {
            switch self {
            case .missing: return "fichier ou piste introuvable"
            case .unreadable: return "format que l'iPhone ne sait pas lire"
            case .export(let e): return e?.localizedDescription ?? "exportation impossible"
            }
        }
    }
}
