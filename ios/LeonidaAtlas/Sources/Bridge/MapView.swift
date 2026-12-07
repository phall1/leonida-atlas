import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// Serves the bundled map page (`Web/`, copied from the web build) at
/// `atlas://app/…`, so its absolute paths (`/assets/…`, `/world/…`) resolve,
/// `fetch` works, and nothing waits on the network.
@MainActor
final class BundleSchemeHandler: NSObject, WKURLSchemeHandler {
    static let scheme = "atlas"
    static let root = Bundle.main.url(forResource: "Web", withExtension: nil)
    static var entry: URL? {
        guard let root, FileManager.default.fileExists(atPath: root.appending(path: "embed/index.html").path(percentEncoded: false)) else { return nil }
        return URL(string: "\(scheme)://app/embed/index.html")
    }

    func webView(_: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url, let root = Self.root else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        var path = url.path(percentEncoded: false)
        if path.hasSuffix("/") { path += "index.html" }
        let file = root.appending(path: String(path.drop { $0 == "/" })).standardizedFileURL
        guard file.path.hasPrefix(root.standardizedFileURL.path), let data = try? Data(contentsOf: file) else {
            task.didReceive(HTTPURLResponse(url: url, statusCode: 404, httpVersion: "HTTP/1.1", headerFields: [:])!)
            task.didFinish()
            return
        }
        let mime = file.pathExtension == "bin" ? "application/octet-stream" : UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        let headers = [
            "Content-Type": mime,
            "Content-Length": "\(data.count)",
            "Access-Control-Allow-Origin": "*",
            "Cache-Control": "no-cache",
        ]
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers)!)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_: WKWebView, stop _: any WKURLSchemeTask) {}
}

/// Breaks the retain cycle between WKUserContentController and its handler.
@MainActor
private final class WeakHandler: NSObject, WKScriptMessageHandler {
    weak var target: MapController?
    init(_ target: MapController) { self.target = target }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(controller, didReceive: message)
    }
}

/// Owns the map's web view and both directions of the bridge. Commands sent
/// before the page is ready wait; state commands (markers, route, found…) are
/// sent only when they change and replayed if the page reloads.
@MainActor
final class MapController: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    static let remote = URL(string: "https://gta.phall.io/embed/")!

    let webView: WKWebView
    let events: AsyncStream<MapEvent>
    private let continuation: AsyncStream<MapEvent>.Continuation
    private var ready = false
    private var pending: [MapCommand] = []
    /// The latest of each state command, by type.
    private var state: [String: MapCommand] = [:]
    private static let stateful: Set<String> = ["setMarkers", "setRoute", "setFound", "setLayers", "setSelected", "setDim", "setMe", "setInsets", "setTheme"]

    /// Where the page came from: the app bundle, or the live site when the build had no map.
    private(set) var source: URL

    override init() {
        (events, continuation) = AsyncStream.makeStream(of: MapEvent.self, bufferingPolicy: .bufferingNewest(64))
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(BundleSchemeHandler(), forURLScheme: BundleSchemeHandler.scheme)
        configuration.preferences.isTextInteractionEnabled = false
        configuration.suppressesIncrementalRendering = false
        configuration.allowsInlineMediaPlayback = true
        let webView = WKWebView(frame: .zero, configuration: configuration)
        webView.isOpaque = false
        webView.backgroundColor = UIColor(Theme.water)
        webView.scrollView.backgroundColor = UIColor(Theme.water)
        webView.scrollView.isScrollEnabled = false
        webView.scrollView.bounces = false
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.allowsLinkPreview = false
        webView.allowsBackForwardNavigationGestures = false
        #if DEBUG
        webView.isInspectable = true
        #endif
        self.webView = webView
        // The theme on, before the page paints (the page reads `?theme=`); `setTheme` follows changes.
        source = Self.themed(BundleSchemeHandler.entry ?? Self.remote)
        super.init()
        configuration.userContentController.add(WeakHandler(self), name: MapBridge.handlerName)
        webView.navigationDelegate = self
        webView.load(URLRequest(url: source))
    }

    private static func themed(_ url: URL) -> URL {
        url.appending(queryItems: [URLQueryItem(name: "theme", value: ThemeStore.shared.id)])
    }

    func send(_ command: MapCommand) {
        if Self.stateful.contains(command.type) {
            if state[command.type] == command { return }
            state[command.type] = command
        }
        guard ready else {
            pending.append(command)
            return
        }
        deliver(command)
    }

    private func deliver(_ command: MapCommand) {
        guard let json = try? command.json() else { return }
        webView.evaluateJavaScript("window.atlasBridge && window.atlasBridge.receive(\(json))", completionHandler: nil)
    }

    func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let event = MapEvent.from(body: message.body) else { return }
        if case .ready = event {
            ready = true
            // Current state first (a reload starts empty), then what waited.
            let queued = pending
            pending = []
            for command in state.values { deliver(command) }
            for command in queued where !Self.stateful.contains(command.type) { deliver(command) }
        }
        continuation.yield(event)
    }

    // MARK: Navigation

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        ready = false
        webView.load(URLRequest(url: source))
    }

    func webView(_: WKWebView, didFail _: WKNavigation!, withError error: any Error) { fellBack(error) }
    func webView(_: WKWebView, didFailProvisionalNavigation _: WKNavigation!, withError error: any Error) { fellBack(error) }

    private func fellBack(_ error: any Error) {
        continuation.yield(.error(error.localizedDescription))
        guard source != Self.remote else { return }
        source = Self.remote
        ready = false
        webView.load(URLRequest(url: source))
    }

    func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        // The map page never navigates; links (none today) open outside.
        guard let url = action.request.url else { return .cancel }
        if url.scheme == BundleSchemeHandler.scheme || url.host() == Self.remote.host() { return .allow }
        await UIApplication.shared.open(url)
        return .cancel
    }
}

/// The map, full screen, behind the native chrome.
struct MapView: UIViewRepresentable {
    let controller: MapController

    func makeUIView(context _: Context) -> WKWebView { controller.webView }
    func updateUIView(_: WKWebView, context _: Context) {}
}
