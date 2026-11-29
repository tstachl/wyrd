// One source of truth for the App Group id inside the extension.
//
// `build-appex.sh` renders WYRD_APP_GROUP into the appex Info.plist
// (`NSExtensionFileProviderDocumentGroup`) before signing, so the
// Apple-facing grant and every Swift consumer read the same value.
// Anything missing or unrendered falls closed to the default: the
// Harness compiles these sources into an executable with no appex
// Info.plist and must stay deterministic.

import Foundation

private final class AppGroupBundleFinder {}

enum AppGroup {
    /// Generic, non-deployable local placeholder. An Apple Team ID is
    /// a personal deployment input rendered at build time, never a
    /// committed default. Keep in step with the Rust accessor and the
    /// shell helper; the Harness pins cross-language agreement.
    static let defaultIdentifier = "dev.group.md.enesis.wyrd"
    static let environmentKey = "WYRD_APP_GROUP"

    /// Pure resolution so the Harness can exercise the override and
    /// the fail-closed fallbacks without a signed appex.
    ///
    /// The developer's team id is a build-time input, not a runtime
    /// one (no runtime team read): the sandboxed appex cannot read an
    /// arbitrary env var, and
    /// a runtime-only team id would make the registrar, appex and
    /// owner disagree. The shell helper and the Rust build script
    /// consume it and render the resulting id into the Info.plist,
    /// the entitlements and the launchd argv. Swift reads that
    /// rendered value as authoritative.
    static func identifier(from environment: [String: String], info: [String: Any]?) -> String {
        // The unsandboxed registrar can read the override directly;
        // the sandboxed appex cannot, so its build-rendered Info.plist
        // is the authoritative source there.
        let fromEnv = environment[environmentKey]?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !fromEnv.isEmpty {
            return fromEnv
        }
        guard let extensionInfo = info?["NSExtension"] as? [String: Any],
            let raw = extensionInfo["NSExtensionFileProviderDocumentGroup"] as? String
        else {
            return defaultIdentifier
        }
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty, !value.hasPrefix("@") else {
            return defaultIdentifier
        }
        return value
    }

    static let identifier: String = {
        let info = Bundle(for: AppGroupBundleFinder.self).infoDictionary
        return identifier(from: ProcessInfo.processInfo.environment, info: info)
    }()
}
