import Foundation
import XCTest

/// Lets the CI take a sample of the threads of the app when a test of the screen fails. A wait
/// that timed out may mean that the app is stuck, as the dialog of the download that stayed
/// (#1813): the sample shows where, while the app is still in that state. The tear-down ends the
/// app a moment later, so the sample is taken before it.
///
/// On a failure, this writes `<n>-<test>.request` into the folder that `PETA_HANGS` names, and
/// waits until `<n>-<test>.done` is there, at most `wait` seconds. coverage.sh sets the folder
/// (as `TEST_RUNNER_PETA_HANGS`) and takes the sample from the Mac. Without `PETA_HANGS`, as in
/// Xcode, it does nothing. A test that passes waits for nothing.
final class Hangs: NSObject, XCTestObservation {
    /// Longer than coverage.sh takes for the sample, which lasts 3 seconds
    private static let wait: TimeInterval = 30
    private static let lock = NSLock()
    private nonisolated(unsafe) static var watching = false

    private let folder: URL
    private var failures = 0

    private init(folder: URL) {
        self.folder = folder
    }

    /// Starts to watch the tests of this run, once.
    static func watch() {
        guard let path = ProcessInfo.processInfo.environment["PETA_HANGS"], !path.isEmpty else { return }
        let first = lock.withLock {
            defer { watching = true }
            return !watching
        }
        if first {
            XCTestObservationCenter.shared.addTestObserver(Hangs(folder: URL(fileURLWithPath: path, isDirectory: true)))
        }
    }

    func testCase(_ testCase: XCTestCase, didRecord issue: XCTIssue) {
        // Only an issue that fails the test. A warning fails none: the checker of the threads
        // records one in nearly every test that passes (a thread that waits on one of a lower
        // priority), and each would cost a sample. Not by the type of the issue either: a wait
        // on an app that is stuck fails as a system issue ("Failed to get matching snapshots")
        guard issue.isFailure else { return }
        failures += 1
        // "-[PetaJournalUITests.SyncScreenTests testA]" gives "SyncScreenTests-testA"
        let test = testCase.name
            .split(whereSeparator: { !$0.isLetter && !$0.isNumber })
            .suffix(2)
            .joined(separator: "-")
        let name = "\(failures)-\(test)"
        let request = folder.appendingPathComponent("\(name).request")
        let done = folder.appendingPathComponent("\(name).done")
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        } catch {
            return
        }
        // Woken by each change in the folder, as when coverage.sh puts the file of the end
        // there: a wait for that state, not for a time
        let place = open(folder.path, O_EVTONLY)
        guard place >= 0 else { return }
        let changed = DispatchSemaphore(value: 0)
        let watch = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: place, eventMask: .write, queue: .global())
        watch.setEventHandler { changed.signal() }
        watch.setCancelHandler { close(place) }
        watch.resume()
        defer { watch.cancel() }
        do {
            try "\(testCase.name)\n\(issue.compactDescription)\n".write(to: request, atomically: true, encoding: .utf8)
        } catch {
            return
        }
        let until = DispatchTime.now() + Hangs.wait
        while !FileManager.default.fileExists(atPath: done.path), changed.wait(timeout: until) == .success {}
    }
}
