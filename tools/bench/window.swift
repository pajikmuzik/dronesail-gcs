// Prints the number of the window that a process owns, for `screencapture -l`.
import CoreGraphics

let windows = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
let mine = windows.filter {
    ($0["kCGWindowOwnerPID"] as? Int) == Int(CommandLine.arguments[1]) && ($0["kCGWindowLayer"] as? Int) == 0
}
func height(_ window: [String: Any]) -> Double {
    ((window["kCGWindowBounds"] as? [String: Any])?["Height"] as? Double) ?? 0
}
if let window = mine.max(by: { height($0) < height($1) }) {
    print(window["kCGWindowNumber"] ?? "")
}
