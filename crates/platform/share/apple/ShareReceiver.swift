import Foundation
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
typealias ShareController = NSViewController
#else
import UIKit
typealias ShareController = UIViewController
#endif

/// This view controller belongs to the application's Share Extension target.
@objc(FFCrateShareReceiver)
final class FFCrateShareReceiver: ShareController {
    private var started = false

    override func loadView() {
        #if os(macOS)
        view = NSView(frame: CGRect(x: 0, y: 0, width: 240, height: 96))
        let label = NSTextField(labelWithString: "Receiving attachment…")
        #else
        view = UIView(); view.backgroundColor = .systemBackground
        let label = UILabel(); label.text = "Receiving attachment…"
        #endif
        label.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(label)
        NSLayoutConstraint.activate([label.centerXAnchor.constraint(equalTo: view.centerXAnchor),
                                     label.centerYAnchor.constraint(equalTo: view.centerYAnchor)])
    }

    #if os(macOS)
    override func viewDidAppear() { super.viewDidAppear(); receive() }
    #else
    override func viewDidAppear(_ animated: Bool) { super.viewDidAppear(animated); receive() }
    #endif

    private func receive() {
        guard !started, let context = extensionContext else { return }
        started = true
        Task {
            do {
                try await ShareDelivery.receive(items: context.inputItems.compactMap { $0 as? NSExtensionItem })
                context.completeRequest(returningItems: [])
            } catch { context.cancelRequest(withError: error) }
        }
    }
}

private enum ShareDelivery {
    struct Failure: LocalizedError {
        let errorDescription: String?
        init(_ text: String) { errorDescription = text }
    }

    static func receive(items: [NSExtensionItem]) async throws {
        let manager = FileManager.default
        guard let group = Bundle.main.object(forInfoDictionaryKey: "FFCrateShareAppGroup") as? String,
              let container = manager.containerURL(forSecurityApplicationGroupIdentifier: group) else {
            throw Failure("The Share Extension needs the application's App Group.")
        }
        let providers = items.flatMap { $0.attachments ?? [] }
        guard providers.count <= 16 else { throw Failure("Too many attachments.") }
        let root = container.appendingPathComponent("ffcrate-incoming", isDirectory: true)
        try manager.createDirectory(at: root, withIntermediateDirectories: true)
        guard try manager.contentsOfDirectory(atPath: root.path).count < 64 else { throw Failure("The share inbox is full.") }
        let id = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
        let stage = root.appendingPathComponent(".\(id)", isDirectory: true)
        let final = root.appendingPathComponent(id, isDirectory: true)
        try manager.createDirectory(at: stage, withIntermediateDirectories: false)
        defer { try? manager.removeItem(at: stage) }

        var title = String(items.first?.attributedTitle?.string.prefix(4096) ?? "")
        var text = String(items.first?.attributedContentText?.string.prefix(4096) ?? "")
        var link = ""
        var fields: [String] = []
        var remaining = 128 * 1024 * 1024
        for (index, provider) in providers.enumerated() {
            let types = provider.registeredTypeIdentifiers.compactMap { UTType($0) }
            if let type = types.first(where: { $0.conforms(to: .pdf) || $0.conforms(to: .image) }) {
                let file = try await copy(provider: provider, type: type, stage: stage, index: index, limit: remaining)
                remaining -= file.bytes
                fields += [file.name, type.preferredMIMEType ?? "application/octet-stream", final.appendingPathComponent(file.key).path]
            } else if provider.hasItemConformingToTypeIdentifier(UTType.url.identifier),
                      let url = try await provider.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL,
                      !url.isFileURL, ["https", "http"].contains(url.scheme?.lowercased() ?? "") {
                link = String(url.absoluteString.prefix(4096))
            } else if provider.hasItemConformingToTypeIdentifier(UTType.plainText.identifier),
                      let content = try await provider.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String {
                if text.isEmpty { text = String(content.prefix(4096)) }
            }
        }
        if title.isEmpty, let name = fields.first { title = name }
        guard !title.isEmpty || !text.isEmpty || !link.isEmpty || !fields.isEmpty else { throw Failure("No supported share content.") }
        let packet = ([id, title, text, link] + fields).reduce(into: "ready") { result, field in
            result += "\t" + field.utf8.map { String(format: "%02x", $0) }.joined()
        }
        guard packet.utf8.count <= 256 * 1024 else { throw Failure("Too much share metadata.") }
        try Data(packet.utf8).write(to: stage.appendingPathComponent("share.packet"), options: .atomic)
        try manager.moveItem(at: stage, to: final)
    }

    private static func copy(provider: NSItemProvider, type: UTType, stage: URL, index: Int, limit: Int)
        async throws -> (name: String, key: String, bytes: Int) {
        let suggestedName = provider.suggestedName
        return try await withCheckedThrowingContinuation { continuation in
            provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { location, failure in
                do {
                    guard let location else { throw failure ?? Failure("The attachment could not be opened.") }
                    let metadata = try location.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
                    guard metadata.isRegularFile == true, let size = metadata.fileSize, size > 0, size <= limit else {
                        throw Failure("The attachment exceeds the share limit.")
                    }
                    let label = (suggestedName ?? location.deletingPathExtension().lastPathComponent)
                        .unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) || " _-".unicodeScalars.contains($0) }
                    let base = String(String.UnicodeScalarView(label.prefix(32))).trimmingCharacters(in: .whitespaces)
                    let name = (base.isEmpty ? "attachment" : base) + "." + (type.preferredFilenameExtension ?? "bin")
                    let key = "\(index)-\(name)"
                    if type.conforms(to: .pdf) {
                        let input = try FileHandle(forReadingFrom: location)
                        defer { try? input.close() }
                        guard try input.read(upToCount: 5) == Data("%PDF-".utf8) else { throw Failure("The attachment has no PDF header.") }
                    }
                    try FileManager.default.copyItem(at: location, to: stage.appendingPathComponent(key))
                    continuation.resume(returning: (name, key, size))
                } catch { continuation.resume(throwing: error) }
            }
        }
    }
}
