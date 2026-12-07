import AppIntents

struct OpenFilesAndTransfers: FFCrateRouteIntent {
    static let title: LocalizedStringResource = "Open Files and Transfers"
    static let route = "local.factory.ffcrate.storybook://app/files-and-transfers/"
}

struct FFCrateShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: OpenFilesAndTransfers(), phrases: ["Open transfers in \(.applicationName)"],
                    shortTitle: "Files and Transfers", systemImageName: "tray.and.arrow.down")
    }
}
