import Photos
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

struct ContentView: View {
    @EnvironmentObject private var store: Store
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage("askResolution") private var askResolution = false
    @State private var link = ""
    @State private var tab = Tab.current
    @State private var showSettings = false
    @State private var preview: URL?
    @State private var lastPasted = ""

    enum Tab { case current, history }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                header
                linkCard
                Picker("", selection: $tab) {
                    Text("Téléchargements (\(store.jobs.count))").tag(Tab.current)
                    Text("Historique (\(store.history.count))").tag(Tab.history)
                }
                .pickerStyle(.segmented)

                if tab == .current {
                    if store.jobs.isEmpty {
                        empty("Tes téléchargements apparaîtront ici.")
                    }
                    ForEach(store.jobs) { job in
                        JobCard(job: job, preview: $preview, retry: { url in
                            link = url
                            store.remove(job)
                        })
                    }
                } else {
                    if store.history.isEmpty {
                        empty("Rien pour l'instant : chaque téléchargement réussi sera noté ici.")
                    }
                    ForEach(store.history) { entry in
                        HistoryCard(entry: entry, preview: $preview, redownload: { url in
                            // Le lien revient dans le champ : un appui sur Vidéo ou Audio suffit.
                            link = url
                            tab = .current
                        })
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .frame(maxWidth: 760)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Theme.background.ignoresSafeArea())
        .sheet(isPresented: $showSettings) { SettingsView(askResolution: $askResolution) }
        .sheet(isPresented: analysisShown) { ResolutionSheet() }
        .quickLookPreview($preview)
        .onAppear(perform: pasteCopiedLink)
        .onChange(of: scenePhase) { phase in
            if phase == .active { pasteCopiedLink() }
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            Text("Chope").font(.system(size: 28, weight: .bold))
            Text("vidéos et musiques depuis un lien").font(.subheadline).foregroundStyle(Theme.muted)
                .lineLimit(1).minimumScaleFactor(0.8)
            Spacer()
            Button { showSettings = true } label: { Image(systemName: "gearshape").font(.title3) }
                .accessibilityLabel("Réglages")
        }
    }

    private var linkCard: some View {
        Card {
            HStack(spacing: 10) {
                TextField("Colle un lien : YouTube, Instagram, X, TikTok…", text: $link)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .keyboardType(.URL)
                    .submitLabel(.go)
                    .onSubmit { tap(.video) }
                    .padding(10)
                    .background(Color.black.opacity(0.35), in: RoundedRectangle(cornerRadius: 8))
                Button("Coller") {
                    if let s = UIPasteboard.general.string { link = s.trimmingCharacters(in: .whitespacesAndNewlines) }
                }
                .buttonStyle(.bordered)
                .tint(.white)
            }
            HStack(spacing: 10) {
                Button { tap(.video) } label: {
                    Text("Vidéo").font(.headline).frame(maxWidth: .infinity, minHeight: 34)
                }
                .buttonStyle(.borderedProminent)
                Button { tap(.audio) } label: {
                    Text("Audio (M4A)").font(.headline).frame(maxWidth: .infinity, minHeight: 34)
                }
                .buttonStyle(.bordered)
                .tint(.white)
            }
            if let m = store.message {
                Text(m).font(.footnote).foregroundStyle(Theme.error)
            }
        }
    }

    private func empty(_ text: String) -> some View {
        Text(text).foregroundStyle(Theme.muted).multilineTextAlignment(.center)
            .frame(maxWidth: .infinity).padding(.top, 24)
    }

    private var analysisShown: Binding<Bool> {
        Binding(get: { store.analysis != nil }, set: { if !$0 { store.analysis = nil } })
    }

    private func tap(_ kind: Kind) {
        if store.tap(kind, link: link, askResolution: askResolution) && !(kind == .video && askResolution) {
            link = ""
            tab = .current
        }
    }

    /// Un lien copié dans une autre app ? On le colle tout seul (comme sur PC).
    private func pasteCopiedLink() {
        let pb = UIPasteboard.general
        guard link.isEmpty, pb.hasStrings || pb.hasURLs else { return }
        // Détecter un lien ne déclenche pas l'alerte « Autoriser à coller » ; le lire, si.
        pb.detectPatterns(for: [\.probableWebURL]) { result in
            guard (try? result.get())?.contains(\.probableWebURL) == true else { return }
            DispatchQueue.main.async {
                guard let text = pb.url?.absoluteString ?? pb.string,
                      let url = normalizeURL(text), url != lastPasted, link.isEmpty else { return }
                lastPasted = url
                link = url
            }
        }
    }
}

// MARK: - Cartes

struct Card<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 10) { content }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: 10))
    }
}

private struct Badge: View {
    let kind: String
    var body: some View {
        Text(kind == "video" ? "VIDÉO" : "AUDIO")
            .font(.caption2.weight(.bold)).foregroundStyle(Theme.accent)
    }
}

struct JobCard: View {
    @EnvironmentObject private var store: Store
    let job: Job
    @Binding var preview: URL?
    let retry: (String) -> Void
    @State private var note: String?

    var body: some View {
        Card {
            HStack(spacing: 8) {
                Badge(kind: job.kind.rawValue)
                Text(job.title).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                if case .done = job.status { removeButton }
                if case .failed = job.status { removeButton }
            }
            switch job.status {
            case .preparing(let text):
                HStack(spacing: 8) { ProgressView(); Text(text).foregroundStyle(Theme.muted) }
            case .downloading(let percent, let speed, let eta):
                ProgressView(value: percent, total: 100)
                HStack {
                    Text("\(Int(percent)) %")
                    Text([speed, eta.isEmpty ? "" : "reste \(eta)"].filter { !$0.isEmpty }.joined(separator: " · "))
                        .foregroundStyle(Theme.muted)
                }
                .font(.footnote)
            case .assembling:
                HStack(spacing: 8) {
                    ProgressView()
                    Text(job.kind == .video ? "Assemblage de la vidéo et du son…" : "Finalisation…")
                        .foregroundStyle(Theme.muted)
                }
            case .done(let file):
                HStack(spacing: 6) {
                    Text("Terminé").foregroundStyle(Theme.accent)
                    Text(note ?? file.lastPathComponent).font(.footnote).foregroundStyle(Theme.muted).lineLimit(1)
                }
                if let warning = job.warning {
                    Text(warning).font(.footnote).foregroundStyle(Theme.error)
                }
                FileActions(file: file, isVideo: job.kind == .video, preview: $preview, note: $note)
            case .failed(let message):
                Text(message).font(.footnote).foregroundStyle(Theme.error)
                Button("Réessayer") { retry(job.url) }.buttonStyle(.bordered).controlSize(.small)
            }
        }
    }

    private var removeButton: some View {
        Button { store.remove(job) } label: { Image(systemName: "xmark").foregroundStyle(Theme.muted) }
            .accessibilityLabel("Retirer")
    }
}

struct HistoryCard: View {
    let entry: HistoryEntry
    @Binding var preview: URL?
    let redownload: (String) -> Void
    @State private var note: String?

    var body: some View {
        let exists = FileManager.default.fileExists(atPath: entry.fileURL.path)
        Card {
            HStack(spacing: 8) {
                Badge(kind: entry.kind)
                Text(entry.title).lineLimit(1).truncationMode(.middle)
            }
            Text(note ?? (entry.date + (exists ? "" : " · fichier supprimé")))
                .font(.footnote).foregroundStyle(Theme.muted)
            HStack(spacing: 8) {
                if exists {
                    FileActions(file: entry.fileURL, isVideo: entry.kind == "video", preview: $preview, note: $note)
                }
                Spacer(minLength: 0)
                Menu {
                    Button { redownload(entry.url) } label: { Label("Retélécharger", systemImage: "arrow.down.circle") }
                    Button {
                        UIPasteboard.general.string = entry.url
                        note = "Lien copié"
                    } label: { Label("Copier le lien", systemImage: "link") }
                } label: {
                    Image(systemName: "ellipsis.circle").font(.title3)
                }
                .accessibilityLabel("Plus")
            }
        }
    }
}

/// Ouvrir, Partager, Photos (vidéos), Fichiers.
struct FileActions: View {
    let file: URL
    let isVideo: Bool
    @Binding var preview: URL?
    @Binding var note: String?

    var body: some View {
        HStack(spacing: 8) {
            Button("Ouvrir") { preview = file }
            ShareLink(item: file) { Text("Partager") }
            if isVideo {
                Button("Photos") { saveToPhotos() }
            }
            Button("Fichiers") { showInFiles() }
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
        .lineLimit(1)
    }

    /// Ouvre l'app Fichiers sur le dossier de Chope (« Afficher dans le dossier » du PC).
    private func showInFiles() {
        let dir = file.deletingLastPathComponent().path
        if let url = URL(string: "shareddocuments://\(dir.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? dir)") {
            UIApplication.shared.open(url)
        }
    }

    private func saveToPhotos() {
        PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
            guard status == .authorized || status == .limited else {
                DispatchQueue.main.async { note = "Accès à Photos refusé (Réglages › Chope › Photos)." }
                return
            }
            PHPhotoLibrary.shared().performChanges {
                PHAssetCreationRequest.creationRequestForAssetFromVideo(atFileURL: file)
            } completionHandler: { ok, _ in
                DispatchQueue.main.async {
                    note = ok ? "Enregistrée dans Photos" : "Photos ne lit pas ce format de vidéo."
                }
            }
        }
    }
}

// MARK: - Choix de la résolution

struct ResolutionSheet: View {
    @EnvironmentObject private var store: Store
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                switch store.analysis {
                case .running, .none:
                    HStack(spacing: 10) { ProgressView(); Text("Analyse du lien…") }
                case .ready(let url, let title, let heights):
                    Section(title) {
                        if heights.isEmpty {
                            Text("Ce site ne détaille pas les résolutions : la meilleure sera prise.")
                            Button("Télécharger") { choose(url, nil) }
                        }
                        ForEach(heights, id: \.self) { h in
                            Button(label(h)) { choose(url, h) }
                        }
                    }
                }
            }
            .navigationTitle("Choisir la résolution")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { store.analysis = nil } }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func label(_ h: Int) -> String {
        switch h {
        case 2160...: return "\(h)p  (4K)"
        case 1440: return "\(h)p  (2K)"
        case 1080: return "\(h)p  (Full HD)"
        case 720: return "\(h)p  (HD)"
        default: return "\(h)p"
        }
    }

    private func choose(_ url: String, _ h: Int?) {
        store.analysis = nil
        store.start(.video, url: url, height: h)
    }
}

// MARK: - Réglages

struct SettingsView: View {
    @Binding var askResolution: Bool
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Toggle("Me demander la résolution", isOn: $askResolution)
                Section {
                    Text("Sinon, la meilleure résolution que l'appareil sait lire est prise.")
                        .font(.footnote).foregroundStyle(Theme.muted)
                }
                Section("Où sont les fichiers ?") {
                    Text("Dans l'app Fichiers : Sur mon iPhone › Chope (ou Sur mon iPad). Le bouton Photos y copie une vidéo.")
                    Button("Ouvrir le dossier dans Fichiers") {
                        let dir = Paths.downloads.path
                        if let url = URL(string: "shareddocuments://\(dir.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? dir)") {
                            UIApplication.shared.open(url)
                        }
                    }
                }
                Section("Formats") {
                    Text("Vidéos en MP4 (H.264 ou HEVC, et AV1 sur les appareils qui le décodent), lisibles par Photos. Son en M4A (AAC), lisible partout.")
                }
                Section("Bon à savoir") {
                    Text("Garde Chope ouverte pendant un téléchargement : iOS le met en pause peu après qu'on quitte l'app. Le moteur yt-dlp se met à jour tout seul, une fois par jour au maximum.")
                }
            }
            .navigationTitle("Réglages")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("OK") { dismiss() } } }
        }
    }
}
