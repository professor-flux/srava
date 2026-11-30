// srava-helper — the platform reach the Rust side deliberately does not have.
//
//   geometry            one JSON object: pointer, displays, frontmost window,
//                       and whether screen recording is permitted
//   capture <id> <max>  one display as PNG on stdout, downscaled
//   trigger <chord>     watch a modifier chord, write "down <x> <y>" (where
//                       the pointer was) and "up" lines to
//                       stdout — a pipe only the parent can read — and
//                       "cancel" when a key joins it (a shortcut)
//
// Exit codes are the error channel: 0 success, 1 unavailable, 2 refused.
// Refused is reserved for the two grants a person must go into System
// Settings to give — screen recording, and input monitoring. Everything else
// is unavailable: a problem to retry or report, not a permission to go and
// grant.
//
// `screencapture` is deliberately not used. It cannot write to stdout, it
// cannot downscale, and — decisively — it reports exit 0 while writing
// nothing, so its success cannot be trusted. `CGDisplayCreateImage` is not an
// alternative either: it was obsoleted in macOS 15, and neither it nor
// `screencapture` can exclude a window from what it captures, which is
// needed here (`prompt-builder/docs/design.md` §2, The platform).

import AppKit
import CoreGraphics
import Foundation
import ScreenCaptureKit

let UNAVAILABLE: Int32 = 1
let REFUSED: Int32 = 2

/// The processes whose windows are srava's own
/// (`prompt-builder/docs/design.md` §2, The platform).
///
/// srava runs this helper directly, so the parent is srava, and it owns every
/// window srava draws. The helper's own pid owns none — excluding only that
/// would exclude nothing. Both are listed so a helper run by hand, for the
/// tests, still leaves its caller out.
func ownProcesses() -> Set<pid_t> {
    [ProcessInfo.processInfo.processIdentifier, getppid()]
}

func fail(_ message: String, _ code: Int32) -> Never {
    FileHandle.standardError.write("srava-helper: \(message)\n".data(using: .utf8)!)
    exit(code)
}

// MARK: - geometry

/// Every display CoreGraphics considers active, in its own order.
func activeDisplays() -> [CGDirectDisplayID] {
    var count: UInt32 = 0
    guard CGGetActiveDisplayList(0, nil, &count) == .success, count > 0 else { return [] }
    var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
    guard CGGetActiveDisplayList(count, &ids, &count) == .success else { return [] }
    return Array(ids.prefix(Int(count)))
}

/// The frontmost ordinary window.
///
/// Layer 0 excludes the menu bar, Control Centre and other furniture, which
/// sit above it in the list. Our own windows are excluded by pid, so srava
/// never reports itself as the thing a person was looking at
/// (`prompt-builder/docs/design.md` §2, The platform).
func frontmostWindow() -> [String: Any]? {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    guard let windows = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]]
    else { return nil }

    let ours = ownProcesses()
    return windows.first { window in
        let layer = window[kCGWindowLayer as String] as? Int ?? -1
        let pid = window[kCGWindowOwnerPID as String] as? Int32 ?? -1
        return layer == 0 && !ours.contains(pid)
    }
}

func geometry() {
    let displays = activeDisplays()
    if displays.isEmpty { fail("no active displays", UNAVAILABLE) }

    // Top-left, fractional, over the whole desktop. Reported as it is: the
    // flooring belongs to the Rust side, where it is tested
    // (`prompt-builder/docs/design.md` §2, Inside the capture).
    let pointer = CGEvent(source: nil)?.location ?? .zero

    var displayObjects: [[String: Any]] = []
    for id in displays {
        let bounds = CGDisplayBounds(id)
        displayObjects.append([
            "id": Int(id),
            "x": bounds.origin.x,
            "y": bounds.origin.y,
            "w": bounds.size.width,
            "h": bounds.size.height,
        ])
    }

    var active: Any = NSNull()
    if let window = frontmostWindow(),
        let boundsDict = window[kCGWindowBounds as String] as? [String: Any],
        let bounds = CGRect(dictionaryRepresentation: boundsDict as CFDictionary)
    {
        active = [
            "owner": window[kCGWindowOwnerName as String] as? String ?? "",
            // Without an accessibility grant the title is often empty.
            // `active` is best-effort, so that is normal rather than an error.
            "title": window[kCGWindowName as String] as? String ?? "",
            "x": bounds.origin.x,
            "y": bounds.origin.y,
            "w": bounds.size.width,
            "h": bounds.size.height,
        ]
    }

    let payload: [String: Any] = [
        // Ungated and never prompts, unlike CGRequestScreenCaptureAccess.
        // Read here so a refusal is known before anything is captured.
        "screenRecording": CGPreflightScreenCaptureAccess(),
        "pointer": ["x": pointer.x, "y": pointer.y],
        "displays": displayObjects,
        "active": active,
    ]

    guard let data = try? JSONSerialization.data(withJSONObject: payload) else {
        fail("could not serialise the geometry", UNAVAILABLE)
    }
    FileHandle.standardOutput.write(data)
}

// MARK: - capture

/// How many pixels the display draws per point — 2 on a Retina display, 1 on
/// the rest.
///
/// `SCDisplay` reports points and carries no scale, so it is read from the
/// `NSScreen` with the same display id. 1 when no screen claims that id,
/// which captures the points as pixels: the size srava had before this was
/// read at all, and never an upscale.
func backingScale(_ displayID: CGDirectDisplayID) -> Double {
    let screen = NSScreen.screens.first { screen in
        let number = screen.deviceDescription[
            NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
        return number?.uint32Value == displayID
    }
    return Double(screen?.backingScaleFactor ?? 1.0)
}

func capture(displayID: CGDirectDisplayID, maxDimension: Int) async {
    if !CGPreflightScreenCaptureAccess() {
        fail("screen recording is not permitted", REFUSED)
    }

    let content: SCShareableContent
    do {
        content = try await SCShareableContent.excludingDesktopWindows(
            false, onScreenWindowsOnly: true)
    } catch let error as SCStreamError where error.code == .userDeclined {
        // The preflight can pass while ScreenCaptureKit still declines: its
        // own answer on the grant is the one that counts, and it says refused.
        fail("screen recording is not permitted: \(error)", REFUSED)
    } catch {
        // Anything else is not a refusal: it is a genuine unavailability —
        // displays in flux, the daemon unreachable. Mapping it to REFUSED
        // would tell a person to grant something they have already granted.
        fail("could not read shareable content: \(error)", UNAVAILABLE)
    }

    guard let display = content.displays.first(where: { $0.displayID == displayID }) else {
        fail("no display with id \(displayID)", UNAVAILABLE)
    }

    let configuration = SCStreamConfiguration()
    // Downscale before a pixel is encoded, rather than resizing afterwards.
    //
    // `SCDisplay`'s width and height are points, not pixels: a Retina display
    // of 2940x1912 reports 1470x956. The ceiling is the backing store, so it
    // is those points times the scale the display is actually drawn at —
    // clamping to the points themselves captures half the pixels there are,
    // and the overlay, which draws the capture back over the screen it came
    // from, shows every one of them doubled.
    //
    // ScreenCaptureKit renders the composite at whatever size it is asked
    // for, so asking for the backing store is a sharper render and not an
    // upscale of a smaller one.
    let native = Double(max(display.width, display.height)) * backingScale(displayID)
    let scale = min(Double(maxDimension), native) / Double(max(display.width, display.height))
    configuration.width = Int((Double(display.width) * scale).rounded())
    configuration.height = Int((Double(display.height) * scale).rounded())
    configuration.captureResolution = .best
    configuration.showsCursor = false

    // srava's own windows are excluded per window, by the platform, at
    // capture time (`prompt-builder/docs/design.md` §2, The platform). This
    // is the whole reason ScreenCaptureKit is used rather than the plainer
    // path — a filter applied to composited pixels cannot
    // do it correctly once they are composited.
    let ours = ownProcesses()
    let ourWindows = content.windows.filter { window in
        guard let pid = window.owningApplication?.processID else { return false }
        return ours.contains(pid)
    }
    let filter = SCContentFilter(display: display, excludingWindows: ourWindows)

    let image: CGImage
    do {
        image = try await SCScreenshotManager.captureImage(
            contentFilter: filter, configuration: configuration)
    } catch let error as SCStreamError where error.code == .userDeclined {
        // As for the shareable content above: ScreenCaptureKit's own answer
        // on the grant is the one that counts.
        fail("screen recording is not permitted: \(error)", REFUSED)
    } catch {
        fail("capture failed: \(error)", UNAVAILABLE)
    }

    let representation = NSBitmapImageRep(cgImage: image)
    guard let png = representation.representation(using: .png, properties: [:]) else {
        fail("could not encode the capture as PNG", UNAVAILABLE)
    }
    FileHandle.standardOutput.write(png)
}

// MARK: - trigger

/// The modifier chord to watch, as a set of CoreGraphics flags.
///
/// Modifiers only: the gesture is hold-to-speak, and a chord has to be
/// something a person can hold.
func parseChord(_ text: String) -> CGEventFlags? {
    var flags: CGEventFlags = []
    for part in text.uppercased().split(separator: "+") {
        switch part.trimmingCharacters(in: .whitespacesAndNewlines) {
        case "SUPER", "CMD", "COMMAND": flags.insert(.maskCommand)
        case "ALT", "OPTION": flags.insert(.maskAlternate)
        case "CTRL", "CONTROL": flags.insert(.maskControl)
        case "SHIFT": flags.insert(.maskShift)
        case "FN", "FUNCTION": flags.insert(.maskSecondaryFn)
        default: return nil
        }
    }
    return flags.isEmpty ? nil : flags
}

final class TriggerState {
    let wanted: CGEventFlags
    var held = false
    /// A key other than a modifier went down while the chord was held: the
    /// chord was the start of a shortcut, not a press meant for srava.
    var spoilt = false
    /// Set once, right after `tapCreate` returns. The system can disable a
    /// tap at any time, and the callback needs this to re-enable it.
    var tap: CFMachPort?
    /// Sees that some key went down — never which — and is enabled only
    /// while the chord is held, so nothing is observed outside a press the
    /// person made.
    var keys: CFMachPort?

    init(wanted: CGEventFlags) {
        self.wanted = wanted
    }

    /// One word per edge, one line each, on stdout.
    ///
    /// `FileHandle.write` is unbuffered, so an edge is on the pipe the moment
    /// it happens. If srava has gone the write raises SIGPIPE and this process
    /// ends, which is what it should do with nobody left to tell.
    func send(_ word: String) {
        FileHandle.standardOutput.write("\(word)\n".data(using: .utf8)!)
    }

    /// Both edges, from one tap. macOS gives a real release edge for a
    /// modifier combination, so nothing has to poll for the release.
    ///
    /// The down edge carries where the pointer was, in the same desktop
    /// coordinates and the same rounding as `point`: the listening panel is
    /// drawn beside it before any capture lands
    /// (prompt-builder/docs/design.md §1, `Press`).
    func flagsChanged(_ flags: CGEventFlags, at: CGPoint) {
        let nowHeld = flags.intersection(wanted) == wanted
        if nowHeld == held { return }
        held = nowHeld
        if let keys { CGEvent.tapEnable(tap: keys, enable: nowHeld) }
        if nowHeld {
            spoilt = false
            send("down \(Int(at.x.rounded())) \(Int(at.y.rounded()))")
        } else if !spoilt {
            send("up")
        }
    }

    /// The pointer moved while the chord was held
    /// (`prompt-builder/docs/design.md` §2, The platform).
    ///
    /// Watched, never received: this tap is `.listenOnly` and the sheet
    /// ignores the mouse, so the movement reaches whatever is underneath
    /// exactly as it would have. What is reported is where it went.
    ///
    /// In CoreGraphics' desktop coordinates, top-left origin, as the tap
    /// reports them — the same space `geometry` gives each display's bounds
    /// in. Which display the position is on, and its corner, are subtracted
    /// in Rust, where the screen a sheet went up over is known, so there is
    /// one place that knows about origins rather than two.
    func moved(_ at: CGPoint) {
        if !held || spoilt { return }
        send("point \(Int(at.x.rounded())) \(Int(at.y.rounded()))")
    }

    /// A key went down with the chord held. ctrl+shift+Tab is a shortcut
    /// for another app, and a chord that opened a gesture on it would take
    /// the screen and the keyboard from that app; the gesture is cancelled
    /// instead, and the release that follows says nothing.
    func keyDown() {
        if !held || spoilt { return }
        spoilt = true
        send("cancel")
    }
}

func runTrigger(chord: String) {
    guard let wanted = parseChord(chord) else {
        fail("\(chord) is not a modifier chord", UNAVAILABLE)
    }

    // `CGEvent.tapCreate` SUCCEEDS without Input Monitoring — measured on a
    // machine with the grant withheld: it returns a real, non-nil tap, the
    // guard below never fires, and the process sits in `CFRunLoopRun()` alive
    // and permanently deaf, indistinguishable from a chord nobody pressed.
    // `CGPreflightListenEventAccess` is the ungated check that actually
    // reflects the grant.
    if !CGPreflightListenEventAccess() {
        fail(
            "Input Monitoring is not permitted — grant it in System Settings > Privacy & Security > Input Monitoring",
            REFUSED)
    }

    // A daemon killed by a signal never runs its `Drop`, so nothing on the
    // Rust side reaps this process. Measured: after `pkill -9` the helper was
    // still alive with PPID 1, reparented to launchd, holding a live event tap
    // on the user's chord with nothing to deliver to. It does not re-attach to
    // a later daemon — that one spawns its own — so the orphan is a pure leak
    // reading modifier keys until killed by hand.
    //
    // Watch the parent itself rather than trapping signals: SIGKILL cannot be
    // caught, and that is exactly the case `Drop` already fails to cover. A
    // process source is the kernel's own notice (kqueue's NOTE_EXIT), so the
    // helper ends the moment srava does rather than on the next poll.
    //
    // If srava died before this line ran, the parent is already launchd and
    // there is nothing left to watch — which is the condition itself.
    let parent = getppid()
    if parent == 1 { exit(0) }
    let watchdog = DispatchSource.makeProcessSource(
        identifier: parent, eventMask: .exit, queue: .global())
    watchdog.setEventHandler { exit(0) }
    watchdog.resume()
    // A parent that exited between `getppid` and `resume` raises no event;
    // checked once more now that the source is armed.
    if getppid() != parent { exit(0) }

    let state = TriggerState(wanted: wanted)

    let callback: CGEventTapCallBack = { _, type, event, userInfo in
        guard let userInfo else { return Unmanaged.passUnretained(event) }
        let state = Unmanaged<TriggerState>.fromOpaque(userInfo).takeUnretainedValue()
        switch type {
        case .flagsChanged:
            state.flagsChanged(event.flags, at: event.location)
        case .keyDown:
            state.keyDown()
        // Both, because the system substitutes the dragged event for the
        // moved one whenever any button is down. Neither implies a button
        // was pressed: the chord is the whole mode.
        case .mouseMoved, .leftMouseDragged:
            state.moved(event.location)
        case .tapDisabledByTimeout, .tapDisabledByUserInput:
            // The system disables a tap under load, or when a person disables
            // event taps. Either way the process would otherwise keep running
            // deaf, with no error and no exit code — indistinguishable from
            // the chord simply not being pressed.
            if let tap = state.tap {
                CGEvent.tapEnable(tap: tap, enable: true)
            }
            // The key tap is re-enabled only while the chord is held: its
            // whole bargain is to see nothing otherwise.
            if let keys = state.keys, state.held {
                CGEvent.tapEnable(tap: keys, enable: true)
            }
        default:
            break
        }
        // Listen-only: the event is always passed through untouched.
        return Unmanaged.passUnretained(event)
    }

    guard
        let tap = CGEvent.tapCreate(
            tap: .cgSessionEventTap,
            place: .headInsertEventTap,
            options: .listenOnly,
            eventsOfInterest: CGEventMask(
                (1 << CGEventType.flagsChanged.rawValue)
                    | (1 << CGEventType.mouseMoved.rawValue)
                    | (1 << CGEventType.leftMouseDragged.rawValue)),
            callback: callback,
            // A raw pointer without a matching retain would be safe only for
            // as long as `CFRunLoopRun()` never returns — which is this
            // process's whole job. Made explicit rather than relied upon:
            // one object is leaked deliberately, in a process that runs until
            // it is killed.
            userInfo: Unmanaged.passRetained(state).toOpaque()
        )
    else {
        fail("could not create an event tap — grant Input Monitoring", REFUSED)
    }
    state.tap = tap

    let source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0)
    CFRunLoopAddSource(CFRunLoopGetCurrent(), source, .commonModes)
    CGEvent.tapEnable(tap: tap, enable: true)

    // A second tap, for key-downs, created disabled and enabled only while
    // the chord is held. Without it the chord cannot tell a press meant for
    // srava from the start of a shortcut. Best-effort: a chord without it
    // still works, and fires on shortcuts as it did before.
    if let keys = CGEvent.tapCreate(
        tap: .cgSessionEventTap,
        place: .headInsertEventTap,
        options: .listenOnly,
        eventsOfInterest: CGEventMask(1 << CGEventType.keyDown.rawValue),
        callback: callback,
        userInfo: Unmanaged.passUnretained(state).toOpaque()
    ) {
        state.keys = keys
        let keySource = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, keys, 0)
        CFRunLoopAddSource(CFRunLoopGetCurrent(), keySource, .commonModes)
        CGEvent.tapEnable(tap: keys, enable: false)
    }

    // The authoritative check. Measured without the grant: `tapCreate`
    // returns non-nil, but `tapIsEnabled` reads false immediately after
    // `tapEnable(enable: true)` — created, never armed. This also catches a
    // grant revoked between process launch and this line.
    if !CGEvent.tapIsEnabled(tap: tap) {
        fail(
            "the event tap did not enable — grant Input Monitoring in System Settings > Privacy & Security > Input Monitoring",
            REFUSED)
    }

    // Known gap, documented rather than fixed: this catches the grant being
    // missing at startup. Revoked while `CFRunLoopRun()` is already running,
    // there is no callback — revocation is not one of the two disabled states
    // the callback reacts to. Catching that needs `tapIsEnabled` polled on a
    // timer, which is not done here.
    //
    // The watchdog is kept alive explicitly: a dispatch source is cancelled
    // when its last reference goes, and nothing after `resume` uses it.
    withExtendedLifetime(watchdog) { CFRunLoopRun() }
}

/// A rectangle of a PNG on stdin, reduced to fit `maxDimension` if it is
/// larger, written to stdout as a PNG
/// (`prompt-builder/docs/design.md` §2, The platform).
///
/// Here because this process already holds the only image codec srava has:
/// the thing that captured the screen is the thing that can cut a piece out
/// of what it captured, and a decoder in Rust for it would be a second one.
///
/// Never an enlargement. A region already wider than the bound is reduced to
/// it; one smaller is written at the size it was cut out, because
/// interpolated pixels carry no more of a word than the original did.
func thumbnail(maxDimension: Int, crop: CGRect) {
    let data = FileHandle.standardInput.readDataToEndOfFile()
    guard !data.isEmpty, let source = NSBitmapImageRep(data: data) else {
        fail("stdin carried no image", UNAVAILABLE)
    }

    // Clamped rather than trusted. A capture is not always exactly the shape
    // the caller believes, and a crop reaching outside it would be a blank
    // strip down one edge rather than an error anyone could see.
    let wide = CGFloat(source.pixelsWide), high = CGFloat(source.pixelsHigh)
    let x = min(max(crop.minX, 0), wide)
    let y = min(max(crop.minY, 0), high)
    let w = min(crop.width, wide - x)
    let h = min(crop.height, high - y)
    guard w >= 1, h >= 1 else {
        fail("the region asked for lies outside the image", UNAVAILABLE)
    }
    let from = CGRect(x: x, y: y, width: w, height: h)

    let scale = min(1.0, CGFloat(maxDimension) / max(w, h))
    let size = NSSize(width: (w * scale).rounded(), height: (h * scale).rounded())

    guard
        let out = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: Int(size.width), pixelsHigh: Int(size.height),
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
    else {
        fail("could not make a bitmap for the region", UNAVAILABLE)
    }
    out.size = size

    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: out)
    NSGraphicsContext.current?.imageInterpolation = .high
    // `NSBitmapImageRep` draws from the bottom left, and the region arrived
    // in the capture's own top-left pixels: the flip is this subtraction, and
    // getting it wrong crops the mirror image of what was pointed at.
    source.draw(
        in: NSRect(origin: .zero, size: size),
        from: NSRect(x: from.minX, y: high - from.maxY, width: from.width, height: from.height),
        operation: .copy, fraction: 1.0, respectFlipped: false, hints: nil)
    NSGraphicsContext.restoreGraphicsState()

    guard let png = out.representation(using: .png, properties: [:]) else {
        fail("could not encode the region", UNAVAILABLE)
    }
    FileHandle.standardOutput.write(png)
}

// MARK: - entry

let arguments = CommandLine.arguments.dropFirst()
guard let command = arguments.first else {
    fail(
        "usage: srava-helper geometry | capture <id> <max> | trigger <chord> "
            + "| thumbnail <max> <x> <y> <w> <h>", UNAVAILABLE)
}

switch command {
case "geometry":
    geometry()

case "capture":
    let rest = Array(arguments.dropFirst())
    guard rest.count == 2, let id = UInt32(rest[0]), let max = Int(rest[1]) else {
        fail("usage: srava-helper capture <display-id> <max-dimension>", UNAVAILABLE)
    }
    // A semaphore is enough here: this subcommand does one thing and exits,
    // and nothing in it touches AppKit's main thread.
    let done = DispatchSemaphore(value: 0)
    Task {
        await capture(displayID: id, maxDimension: max)
        done.signal()
    }
    done.wait()

case "thumbnail":
    let rest = Array(arguments.dropFirst())
    guard rest.count == 5, let max = Int(rest[0]),
        let x = Double(rest[1]), let y = Double(rest[2]),
        let w = Double(rest[3]), let h = Double(rest[4])
    else {
        fail("usage: srava-helper thumbnail <max> <x> <y> <w> <h>", UNAVAILABLE)
    }
    thumbnail(
        maxDimension: max, crop: CGRect(x: x, y: y, width: w, height: h))

case "trigger":
    let rest = Array(arguments.dropFirst())
    guard rest.count == 1 else {
        fail("usage: srava-helper trigger <chord>", UNAVAILABLE)
    }
    runTrigger(chord: rest[0])

default:
    fail("unknown command \(command)", UNAVAILABLE)
}
