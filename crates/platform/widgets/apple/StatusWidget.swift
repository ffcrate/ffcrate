import Foundation
import SwiftUI
import WidgetKit

private struct WidgetSnapshot: Decodable {
    let title: String
    let detail: String
    let openURL: String
    let updatedAtMs: UInt64

    static var placeholder: Self {
        Self(title: "FFCrate", detail: "Open the app to update this widget.", openURL: "", updatedAtMs: 0)
    }
}

private struct StatusEntry: TimelineEntry {
    let date: Date
    let snapshot: WidgetSnapshot
}

private struct StatusProvider: TimelineProvider {
    let kind: String

    func placeholder(in context: Context) -> StatusEntry { StatusEntry(date: .now, snapshot: .placeholder) }

    func getSnapshot(in context: Context, completion: @escaping (StatusEntry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : current())
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<StatusEntry>) -> Void) {
        let entry = current()
        completion(Timeline(entries: [entry], policy: .after(entry.date.addingTimeInterval(30 * 60))))
    }

    private func current() -> StatusEntry {
        let group = Bundle.main.object(forInfoDictionaryKey: "FFCrateWidgetAppGroup") as? String
        let snapshot = group.flatMap { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }
            .flatMap { try? Data(contentsOf: $0.appendingPathComponent("ffcrate-widgets/\(kind).json")) }
            .flatMap { try? JSONDecoder().decode(WidgetSnapshot.self, from: $0) } ?? .placeholder
        return StatusEntry(date: .now, snapshot: snapshot)
    }
}

/// Use from a WidgetBundle target. Each widget kind has its own App Group snapshot.
public struct FFCrateStatusWidget: Widget {
    public let kind: String
    public init() { self.init(kind: "status") }
    public init(kind: String) { self.kind = kind }

    public var body: some WidgetConfiguration {
        StaticConfiguration(kind: kind, provider: StatusProvider(kind: kind)) { entry in
            VStack(alignment: .leading, spacing: 6) {
                Text(entry.snapshot.title).font(.headline)
                Text(entry.snapshot.detail).font(.subheadline).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .widgetURL(URL(string: entry.snapshot.openURL))
            .containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("Application status")
        .description("Displays the latest status published by the app.")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}
