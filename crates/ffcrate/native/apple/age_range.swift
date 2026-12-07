import DeclaredAgeRange
import UIKit

typealias AgeReply = @convention(c) (UnsafeMutableRawPointer, Int32, Int32, Int32) -> Void

@_cdecl("ff_request_age_range")
func requestAgeRange(
    _ view: UnsafeMutableRawPointer,
    _ first: Int32,
    _ second: Int32,
    _ third: Int32,
    _ context: UnsafeMutableRawPointer,
    _ reply: @escaping AgeReply
) {
    let controller = Unmanaged<UIViewController>.fromOpaque(view).takeUnretainedValue()
    Task { @MainActor in
        guard #available(iOS 26.0, *) else { reply(context, 2, -1, -1); return }
        do {
            let result = try await AgeRangeService.shared.requestAgeRange(
                ageGates: Int(first), second > 0 ? Int(second) : nil, third > 0 ? Int(third) : nil,
                in: controller
            )
            switch result {
            case .sharing(let range):
                reply(context, 0, Int32(range.lowerBound ?? -1), Int32(range.upperBound ?? -1))
            case .declinedSharing: reply(context, 1, -1, -1)
            @unknown default: reply(context, 2, -1, -1)
            }
        } catch AgeRangeService.Error.notAvailable {
            reply(context, 2, -1, -1)
        } catch {
            reply(context, 3, -1, -1)
        }
    }
}
