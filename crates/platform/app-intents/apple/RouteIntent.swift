import AppIntents
import Foundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Compile named AppIntent types in the application target to participate in
/// Xcode's App Intents metadata extraction. Every route is declared at build time.
public protocol FFCrateRouteIntent: AppIntent {
    static var route: String { get }
}

public extension FFCrateRouteIntent {
    static var openAppWhenRun: Bool { true }

    @MainActor
    func perform() async throws -> some IntentResult {
        guard let url = URL(string: Self.route), let scheme = url.scheme,
              let types = Bundle.main.object(forInfoDictionaryKey: "CFBundleURLTypes") as? [[String: Any]],
              types.flatMap({ $0["CFBundleURLSchemes"] as? [String] ?? [] }).contains(scheme) else {
            throw RouteError.unregistered
        }
        #if os(macOS)
        guard NSWorkspace.shared.open(url) else { throw RouteError.rejected }
        #else
        guard await UIApplication.shared.open(url) else { throw RouteError.rejected }
        #endif
        return .result()
    }
}

private enum RouteError: LocalizedError {
    case unregistered, rejected
    var errorDescription: String? {
        switch self {
        case .unregistered: "The application route is not registered."
        case .rejected: "The system could not open this application route."
        }
    }
}
