// Mouse dan keyboard tiruan untuk uji/mac.sh: mouse ke|klik|kanan x y, mouse ketik "teks", mouse spasi (Option+Spasi), mouse esc, mouse enter, mouse bawah, atau mouse latar.
import AppKit
import CoreGraphics
import Foundation

let a = CommandLine.arguments
func send(_ type: CGEventType, _ p: CGPoint, _ button: CGMouseButton = .left) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: p, mouseButton: button)?.post(tap: .cghidEventTap)
    usleep(60_000)
}
if a.count == 3, a[1] == "ketik" {
    for c in a[2].utf16 {
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
            e?.keyboardSetUnicodeString(stringLength: 1, unicodeString: [c])
            e?.post(tap: .cghidEventTap)
            usleep(15_000)
        }
    }
} else if a.count == 2, let key = ["spasi": 49, "esc": 53, "enter": 36, "bawah": 125][a[1]] {
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down)
        if a[1] == "spasi" { e?.flags = .maskAlternate }
        e?.post(tap: .cghidEventTap)
        usleep(40_000)
    }
} else if a.count == 2, a[1] == "latar", let screen = NSScreen.main {
    // Latar polos yang bukan hitam, supaya tepi notch-nya terlihat.
    let picture = NSImage(size: NSSize(width: 64, height: 64), flipped: false) { NSColor(red: 0.35, green: 0.49, blue: 0.66, alpha: 1).setFill(); $0.fill(); return true }
    let file = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("latar.tiff")
    try? picture.tiffRepresentation?.write(to: file)
    try? NSWorkspace.shared.setDesktopImageURL(file, for: screen, options: [:])
} else if a.count == 4, let x = Double(a[2]), let y = Double(a[3]) {
    let p = CGPoint(x: x, y: y)
    send(.mouseMoved, p)
    switch a[1] {
    case "klik":
        send(.leftMouseDown, p)
        send(.leftMouseUp, p)
    case "kanan":
        send(.rightMouseDown, p, .right)
        send(.rightMouseUp, p, .right)
    default: break
    }
} else {
    print("mouse ke|klik|kanan x y, mouse ketik \"teks\", mouse spasi, mouse esc, mouse enter, mouse bawah, atau mouse latar")
    exit(2)
}
