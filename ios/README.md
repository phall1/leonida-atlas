# Leonida Atlas for iOS

A native SwiftUI app (iOS 26+, Swift 6 strict concurrency, Observation) over the same
data as https://gta.phall.io. It opens straight onto the full-bleed map with the sheet
at its search bar. The chrome is native: the sheet with its three heights (search field;
raised or focused, recent searches and four suggestions), ranked lists, cards, the
flamingo hunt, the planner and instant search.
The map is our own WebGL engine (`src/web/engine`), loaded from the app bundle in a
`WKWebView` and driven over a message bridge.

## Build and run

Needs Xcode 27, Bun and Tuist (4.212.0; through mise if you have it).

```sh
bun install
bun run ios:run      # web build → bundle → generate → build → boot "iPhone 17" → install → launch
bun run ios:build    # the same, without launching
bun run ios:test     # unit tests on the simulator
```

`IOS_SIMULATOR="iPhone 17 Pro" bun run ios:run` picks another simulator. To work in Xcode,
run `bun run ios:web` once, then `cd ios && mise x tuist@4.212.0 -- tuist generate`
and open `LeonidaAtlas.xcworkspace`.

What each step does:

- `bun run ios:web`: `data:sql` (the intent bundles), `build` (the web build, including
  the map-only page `embed/index.html`), then `ios:bundle`, which copies the embed page,
  its scripts, the three world packs, the search index and the intent bundles into
  `ios/LeonidaAtlas/Web` (gitignored), and writes the generated test fixtures
  (this checkout's OpenAPI document and the web search's golden rankings).
- `scripts/ios/xcode.ts`: `tuist generate`, then `xcodebuild` for the simulator.
- `bun scripts/ios/assets.ts`: re-renders the app icon and launch mark from our own
  vector logo (`src/web/brand.ts`). Run it when that changes; the outputs are committed.

Links open the app: `leonida-atlas://vehicles/thrax`, `leonida-atlas://places/<id>`,
`leonida-atlas://?intent=cars|scores|flamingos|plan`, `leonida-atlas://?q=bank`,
`leonida-atlas://?find=gun` (typed, not submitted). For automation without the system
prompt: `xcrun simctl launch booted io.phall.leonida-atlas -AtlasOpenURL "leonida-atlas://?intent=cars"`.

## How it fits together

| Folder | What |
|---|---|
| `Sources/API` | The typed client: `Endpoint<Response>` per operation, the contract's models, `AtlasError` (the API's declared errors by `_tag`, plus offline and decoding), and an on-disk cache so anything seen once works offline. |
| `Sources/Search` | `SearchIndex`, a port of `src/web/Find.ts` over the same `search.json`: typo tolerance, slang, intents. Its rankings are tested to match the web's exactly. |
| `Sources/Bridge` | The map bridge (mirrors `src/embed/protocol.ts`) and the `WKWebView` that serves the bundled page at `atlas://app/embed/`. Falls back to https://gta.phall.io/embed/. |
| `Sources/Model` | `AppModel` (`@Observable`, main actor): navigation, loading, the map state derived from the screen, and what's saved on the phone (found flamingos, your pin, chapter, recents). |
| `Sources/Views` | SwiftUI. |

The map bridge: native sends `flyTo`, `fit`, `reset`, `setMarkers`, `setRoute`, `setFound`,
`setLayers`, `setSelected`, `setDim`, `setMe`, `tilt`, `setInsets`; the page sends `ready`,
`firstFrame`, `tapPlace`, `tapMap`, `longPress` (a place peek, or open ground: "I'm here"),
`moveStart` and `camera`. `ios/LeonidaAtlasTests/Fixtures/bridge.json` holds examples both
the Swift tests and `test/embed.test.ts` check.

## On a phone, and TestFlight

The bundle id is `io.phall.leonida-atlas`. Signing needs your Apple developer team:

1. Find your Team ID (developer.apple.com → Membership, 10 characters).
2. `cd ios && TUIST_DEVELOPMENT_TEAM=ABCDE12345 mise x tuist@4.212.0 -- tuist generate`
   (`TUIST_BUNDLE_ID=…` to use another id), then open `LeonidaAtlas.xcworkspace`.
3. Plug in the phone, pick it as the destination, Run. Xcode's automatic signing creates
   the development profile; on the phone, trust the developer under
   Settings → General → VPN & Device Management the first time.
4. TestFlight: in App Store Connect create the app (bundle id above), then in Xcode
   Product → Archive → Distribute App → App Store Connect → Upload. When it has processed,
   add testers under TestFlight. `ITSAppUsesNonExemptEncryption` is already `false`.
   Bump `CFBundleVersion` in `Project.swift` for each upload.
