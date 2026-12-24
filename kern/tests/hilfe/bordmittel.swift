// Liest ein Prüfvideo mit AVFoundation und gibt je Bild seine Nummer und seine Zeit aus. Endet mit Fehler, sobald ein
// Bild nicht lesbar ist.
import AVFoundation

func ende(_ text: String) -> Never {
    FileHandle.standardError.write((text + "\n").data(using: .utf8)!)
    exit(1)
}

let film = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[1]))
let warten = DispatchSemaphore(value: 0)
Task {
    guard let spur = try await film.loadTracks(withMediaType: .video).first else { ende("keine Bildspur") }
    let leser = try AVAssetReader(asset: film)
    let format = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
    let ausgabe = AVAssetReaderTrackOutput(track: spur, outputSettings: format)
    leser.add(ausgabe)
    leser.startReading()
    while let probe = ausgabe.copyNextSampleBuffer() {
        guard let bild = CMSampleBufferGetImageBuffer(probe) else { continue }
        CVPixelBufferLockBaseAddress(bild, .readOnly)
        let punkte = CVPixelBufferGetBaseAddressOfPlane(bild, 0)!.assumingMemoryBound(to: UInt8.self)
        let zeile = CVPixelBufferGetHeight(bild) / 4 * CVPixelBufferGetBytesPerRowOfPlane(bild, 0)
        let breite = CVPixelBufferGetWidth(bild)
        let nummer = (0..<16).reduce(0) { $0 + (punkte[zeile + $1 * breite / 16 + breite / 32] > 125 ? 1 << $1 : 0) }
        CVPixelBufferUnlockBaseAddress(bild, .readOnly)
        print(nummer, CMSampleBufferGetPresentationTimeStamp(probe).seconds)
    }
    if leser.status != .completed { ende("nicht lesbar: \(String(describing: leser.error))") }
    warten.signal()
}
warten.wait()
