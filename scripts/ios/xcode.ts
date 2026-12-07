/**
 * Generates the Xcode project (Tuist) and builds, tests or runs the iOS app
 * on a simulator:
 *
 *   bun scripts/ios/xcode.ts build   # build for the simulator
 *   bun scripts/ios/xcode.ts test    # unit tests (xcodebuild test)
 *   bun scripts/ios/xcode.ts run     # build, boot the simulator, install and launch
 *
 * `IOS_SIMULATOR` picks the device (default "iPhone 17"). The package scripts
 * (`bun run ios:build` and friends) build the web embed first.
 */
import { spawnSync } from "node:child_process"
import { join } from "node:path"

const ios = new URL("../../ios/", import.meta.url).pathname
const device = process.env.IOS_SIMULATOR ?? "iPhone 17"
const derived = join(ios, "build/DerivedData")
const bundleId = process.env.TUIST_BUNDLE_ID ?? "io.phall.leonida-atlas"
const TUIST = "4.212.0"

const run = (command: string, args: ReadonlyArray<string>, options: { readonly quiet?: boolean } = {}) => {
  const result = spawnSync(command, args, { cwd: ios, stdio: options.quiet ? "pipe" : "inherit", encoding: "utf8" })
  if (result.status !== 0) {
    if (options.quiet) process.stderr.write(`${result.stdout ?? ""}${result.stderr ?? ""}`)
    console.error(`ios: ${command} ${args.join(" ")} failed`)
    process.exit(result.status ?? 1)
  }
  return result.stdout ?? ""
}

/** Tuist through mise when it's there (pinned), else whatever `tuist` is on PATH. */
const tuist = (args: ReadonlyArray<string>) => {
  const mise = spawnSync("mise", ["--version"], { stdio: "ignore" }).status === 0
  return mise ? run("mise", ["x", `tuist@${TUIST}`, "--", "tuist", ...args]) : run("tuist", args)
}

const xcodebuild = (action: "build" | "test") =>
  run("xcodebuild", [
    "-workspace", "LeonidaAtlas.xcworkspace",
    "-scheme", "LeonidaAtlas",
    "-destination", `platform=iOS Simulator,name=${device}`,
    "-derivedDataPath", derived,
    "-quiet",
    action
  ])

const mode = process.argv[2] ?? "build"
tuist(["generate", "--no-open"])
if (mode === "test") {
  xcodebuild("test")
} else {
  xcodebuild("build")
  const app = join(derived, "Build/Products/Debug-iphonesimulator/LeonidaAtlas.app")
  console.log(`ios: built ${app}`)
  if (mode === "run") {
    const booted = spawnSync("xcrun", ["simctl", "boot", device], { stdio: "pipe", encoding: "utf8" })
    if (booted.status !== 0 && !booted.stderr.includes("current state: Booted")) {
      process.stderr.write(booted.stderr)
      process.exit(1)
    }
    run("open", ["-a", "Simulator"])
    run("xcrun", ["simctl", "install", device, app])
    run("xcrun", ["simctl", "launch", device, bundleId])
  }
}
