import ProjectDescription

/// Leonida Atlas for iOS. `tuist generate` writes LeonidaAtlas.xcodeproj (gitignored).
///
/// Signing is only needed on a device: set `TUIST_DEVELOPMENT_TEAM` (your Apple
/// team id) before generating, and `TUIST_BUNDLE_ID` to use another bundle id.
let team = Environment.developmentTeam.getString(default: "")
let bundleId = Environment.bundleId.getString(default: "io.phall.leonida-atlas")

let base: SettingsDictionary = [
    "SWIFT_VERSION": "6.0",
    "SWIFT_STRICT_CONCURRENCY": "complete",
    "ENABLE_USER_SCRIPT_SANDBOXING": "YES",
    "DEVELOPMENT_TEAM": .string(team),
    "CODE_SIGN_STYLE": "Automatic",
    "TARGETED_DEVICE_FAMILY": "1",
    "ASSETCATALOG_COMPILER_APPICON_NAME": "AppIcon",
    "ASSETCATALOG_COMPILER_GLOBAL_ACCENT_COLOR_NAME": "AccentColor",
]

let project = Project(
    name: "LeonidaAtlas",
    options: .options(
        automaticSchemesOptions: .disabled,
        disableBundleAccessors: true,
        disableSynthesizedResourceAccessors: true
    ),
    settings: .settings(base: base),
    targets: [
        .target(
            name: "LeonidaAtlas",
            destinations: [.iPhone],
            product: .app,
            bundleId: bundleId,
            deploymentTargets: .iOS("26.0"),
            infoPlist: .extendingDefault(with: [
                "CFBundleDisplayName": "Leonida Atlas",
                "CFBundleShortVersionString": "1.0",
                "CFBundleVersion": "1",
                "UILaunchScreen": [
                    "UIColorName": "LaunchBackground",
                    "UIImageName": "LaunchMark",
                    "UIImageRespectsSafeAreaInsets": true,
                ],
                "UISupportedInterfaceOrientations": ["UIInterfaceOrientationPortrait"],
                "UIUserInterfaceStyle": "Dark",
                "ITSAppUsesNonExemptEncryption": false,
                "LSApplicationCategoryType": "public.app-category.reference",
                // Archivo (SIL OFL 1.1, Resources/Fonts/Archivo-OFL.txt), the web wordmark's face, as a variable font.
                "UIAppFonts": ["Archivo.ttf"],
                // leonida-atlas://vehicles/thrax, leonida-atlas://?intent=cars, leonida-atlas://?find=gun
                "CFBundleURLTypes": [["CFBundleURLName": "io.phall.leonida-atlas", "CFBundleURLSchemes": ["leonida-atlas"]]],
            ]),
            sources: ["LeonidaAtlas/Sources/**"],
            resources: [
                "LeonidaAtlas/Resources/**",
                // The map page, its world packs and the precomputed data, copied by `bun run ios:bundle`.
                .folderReference(path: "LeonidaAtlas/Web"),
            ]
        ),
        .target(
            name: "LeonidaAtlasTests",
            destinations: [.iPhone],
            product: .unitTests,
            bundleId: "\(bundleId).tests",
            deploymentTargets: .iOS("26.0"),
            infoPlist: .default,
            sources: ["LeonidaAtlasTests/**/*.swift"],
            resources: [.folderReference(path: "LeonidaAtlasTests/Fixtures")],
            dependencies: [.target(name: "LeonidaAtlas")]
        ),
    ],
    schemes: [
        .scheme(
            name: "LeonidaAtlas",
            shared: true,
            buildAction: .buildAction(targets: ["LeonidaAtlas"]),
            testAction: .targets(["LeonidaAtlasTests"]),
            runAction: .runAction(executable: "LeonidaAtlas")
        ),
    ]
)
