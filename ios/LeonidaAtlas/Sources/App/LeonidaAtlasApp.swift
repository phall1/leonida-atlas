import SwiftUI

@main
struct LeonidaAtlasApp: App {
    @State private var model = AppModel()

    init() { Typeface.styleNavigationBars() }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
                .preferredColorScheme(.dark)
                .tint(Theme.sodium)
                .foregroundStyle(Theme.bleach, Theme.salt)
                .task {
                    // `-AtlasOpenURL leonida-atlas://…` at launch (UI checks, `simctl launch`): open a link without the system prompt.
                    if let link = UserDefaults.standard.string(forKey: "AtlasOpenURL"), let url = URL(string: link) { model.openLink(url) }
                    await model.start()
                }
                .onOpenURL { model.openLink($0) }
        }
    }
}

extension AppModel {
    /// `https://gta.phall.io/?place=…`, `/vehicles/thrax`, `?intent=cars`, `?q=…`: the site's links open here too.
    func openLink(_ url: URL) {
        let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
        let value = { (name: String) in items.first { $0.name == name }?.value }
        if let place = value("place") { open(.place(place)); return }
        if let intent = value("intent").flatMap(Intent.init(rawValue:)) { open(intent: intent); return }
        if let q = value("q") { submit(q); return }
        if let q = value("find") {
            // Typed, not submitted: the instant results.
            enterMap(detent: .large)
            query = q
            return
        }
        if value("map") != nil { enterMap(detent: SheetHeight.peek); return }
        // A custom-scheme link carries the first path part as its host.
        let host = url.scheme == "leonida-atlas" ? [url.host()].compactMap { $0 } : []
        let parts = host + url.pathComponents.filter { $0 != "/" }
        guard parts.count == 2 else { return }
        let types = ["vehicles": "vehicle", "robberies": "robbery", "missions": "mission", "chapters": "chapter", "properties": "property", "characters": "character", "weapons": "weapon"]
        if parts[0] == "places" { open(.place(parts[1])) }
        else if let type = types[parts[0]] { open(.entity("\(type):\(parts[1])")) }
    }
}
