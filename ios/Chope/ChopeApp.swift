import SwiftUI

@main
struct ChopeApp: App {
    @StateObject private var store = Store()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environmentObject(store)
                .preferredColorScheme(.dark)
                .tint(Theme.accent)
                .onOpenURL { store.open($0) }
        }
    }
}

/// Mêmes couleurs que Chope sur PC et Mac.
enum Theme {
    static let accent = Color(red: 74 / 255, green: 158 / 255, blue: 218 / 255)
    static let error = Color(red: 232 / 255, green: 110 / 255, blue: 110 / 255)
    static let muted = Color(red: 150 / 255, green: 156 / 255, blue: 166 / 255)
    static let card = Color(red: 36 / 255, green: 39 / 255, blue: 46 / 255)
    static let background = Color(red: 29 / 255, green: 31 / 255, blue: 36 / 255)
}
