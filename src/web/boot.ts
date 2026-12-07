import { Effect, Layer } from "effect"
import { FetchHttpClient } from "effect/http"
import { BrowserHost } from "effect/ui/html"
import { App, AppLayers } from "./App.ts"
import { ClientLayer } from "./Client.ts"
import { prefetchLanding } from "./Prefetch.ts"
import { registerServiceWorker } from "./pwa.ts"

BrowserHost.mount(App, {}, document.getElementById("app")!).pipe(
  Layer.provide(Layer.mergeAll(AppLayers, ClientLayer)),
  Layer.provide(FetchHttpClient.layer),
  Layer.launch,
  Effect.runFork
)

prefetchLanding()
registerServiceWorker()
