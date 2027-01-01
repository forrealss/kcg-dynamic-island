// Mouse dan keyboard tiruan untuk uji/mac.sh: mouse ke|klik|kanan x y, atau mouse ketik "teks".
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
    print("mouse ke|klik|kanan x y, atau mouse ketik \"teks\"")
    exit(2)
}
