// Render an SVG file to an exact-size PNG through WebKit.
//
// Usage: snapshot-webview.swift <svg-path> <out-png> <width> <height>
//
// WebKit honors the SVG viewport and relative @font-face URLs, so the
// output geometry is exact: no thumbnail padding to crop away (the
// reason qlmanage is not the renderer here). The snapshot is
// normalized to exactly width x height pixels whatever the display
// scale, so the checked-in PNG is reproducible from any Aqua session.
import AppKit
import WebKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data(("error: \(message)\n".utf8)))
    exit(1)
}

guard CommandLine.arguments.count == 5 else {
    fail("usage: snapshot-webview.swift <svg-path> <out-png> <width> <height>")
}
let svgPath = CommandLine.arguments[1]
let outPath = CommandLine.arguments[2]
guard let width = Double(CommandLine.arguments[3]), width > 0,
    let height = Double(CommandLine.arguments[4]), height > 0
else {
    fail("width and height must be positive numbers")
}

let svgURL = URL(fileURLWithPath: svgPath)
let stageDir = svgURL.deletingLastPathComponent()

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

let webView = WKWebView(
    frame: NSRect(x: 0, y: 0, width: width, height: height),
    configuration: WKWebViewConfiguration())
let window = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: width, height: height),
    styleMask: .borderless, backing: .buffered, defer: false)
window.contentView = webView
window.orderFront(nil)

final class Driver: NSObject, WKNavigationDelegate {
    let webView: WKWebView
    let outPath: String
    let width: Double
    let height: Double
    init(_ webView: WKWebView, _ outPath: String, _ width: Double, _ height: Double) {
        self.webView = webView
        self.outPath = outPath
        self.width = width
        self.height = height
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        webView.evaluateJavaScript("String(document.fonts.status)") { [self] status, _ in
            // document.fonts.ready resolves once the @font-face
            // files staged beside the SVG are usable. A plain
            // timeout would race slow disks; this waits on the
            // actual font state before snapshotting.
            self.webView.evaluateJavaScript("document.fonts.ready.then(() => 'ready')") {
                _, _ in
                self.snapshot()
            }
            _ = status
        }
    }
    func webView(
        _ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error
    ) {
        fail("navigation failed: \(error.localizedDescription)")
    }
    func webView(
        _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
        withError error: Error
    ) {
        fail("provisional navigation failed: \(error.localizedDescription)")
    }
    func snapshot() {
        let config = WKSnapshotConfiguration()
        config.rect = NSRect(x: 0, y: 0, width: self.width, height: self.height)
        config.afterScreenUpdates = true
        self.webView.takeSnapshot(with: config) { [self] image, error in
            if let error = error {
                fail("snapshot failed: \(error.localizedDescription)")
            }
            guard let image = image else {
                fail("snapshot produced no image")
            }
            // Normalize to exactly width x height pixels: the
            // snapshot arrives at the display scale, which differs
            // between a Retina host and a 1x guest.
            let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil,
                pixelsWide: Int(self.width), pixelsHigh: Int(self.height),
                bitsPerSample: 8, samplesPerPixel: 4,
                hasAlpha: true, isPlanar: false,
                colorSpaceName: .deviceRGB,
                bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            NSColor.white.setFill()
            NSRect(x: 0, y: 0, width: self.width, height: self.height).fill()
            image.draw(
                in: NSRect(x: 0, y: 0, width: self.width, height: self.height),
                from: NSRect(origin: .zero, size: image.size),
                operation: .copy, fraction: 1.0)
            NSGraphicsContext.restoreGraphicsState()
            guard let png = rep.representation(using: .png, properties: [:]) else {
                fail("PNG encoding failed")
            }
            do {
                try png.write(to: URL(fileURLWithPath: self.outPath))
            } catch {
                fail("cannot write \(self.outPath): \(error.localizedDescription)")
            }
            exit(0)
        }
    }
}

let driver = Driver(webView, outPath, width, height)
webView.navigationDelegate = driver
webView.loadFileURL(svgURL, allowingReadAccessTo: stageDir)

// Fail closed on a wedged renderer instead of hanging the build.
DispatchQueue.main.asyncAfter(deadline: .now() + 60) {
    fail("timed out waiting for the WebKit snapshot")
}
RunLoop.main.run()
