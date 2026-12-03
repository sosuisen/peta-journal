import Foundation

/// What the app did with the keyboard and the edit, for a test of the screen: a test that
/// fails now and then in the CI, and not on a developer's Mac, tells it with its failure
/// (#1533). Only an app started by a test of the screen records: the test names the folder of
/// the journal (`PETA_ROOT`). An app started by the user makes not even the words of an event.
@MainActor
final class EditEvents {
    static let shared = EditEvents(environment: ProcessInfo.processInfo.environment)

    /// How many events are kept, the last ones.
    private static let kept = 20

    private var events: [String]?
    private let clock: () -> TimeInterval

    init(
        environment: [String: String],
        clock: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }
    ) {
        events = environment["PETA_ROOT"] == nil ? nil : []
        let start = clock()
        self.clock = { clock() - start }
    }

    /// Records the event, with the seconds since the app started.
    func tell(_ event: @autoclosure () -> String) {
        guard events != nil else { return }
        events?.append(String(format: "%.1f %@", clock(), event()))
        if let count = events?.count, count > EditEvents.kept { events?.removeFirst(count - EditEvents.kept) }
    }

    /// The events, from the first kept to the last, on one line.
    var told: String {
        events?.joined(separator: "; ") ?? ""
    }
}
