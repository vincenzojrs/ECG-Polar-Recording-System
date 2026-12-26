import Darwin
import Foundation

// Genera una notte sintetica, la rilegge con i controlli e misura i tempi.
// Uso: benchmark <ore> <cartella di lavoro> [cartella dove conservare la sessione]
// Ogni misura gira in un processo separato (--measure) per avere il picco di memoria corretto.

enum BenchmarkError: Error, LocalizedError {
    case failed(String)
    var errorDescription: String? { if case let .failed(text) = self { return text }; return nil }
}

@main
enum Benchmark {
    static let startNS: Int64 = 1_790_000_000_000_000_000
    static let polarBaseNS: Int64 = 600_000_000_000
    static let sampleRate = 130
    static let repetitions = 5
    static let shiftNS: Int64 = 3_600_000_000_000

    static func main() {
        let args = Array(CommandLine.arguments.dropFirst())
        do {
            if args.first == "--measure" { try measure(Array(args.dropFirst())) } else { try benchmark(args) }
        } catch {
            fputs("FALLITO: \(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    // MARK: Notte sintetica (valori deterministici, nessun dato reale)

    static func microvolts(_ index: Int) -> Int32 { Int32((sin(Double(index) * 2 * .pi / 130) * 1000).rounded()) }

    static func sampleNS(second: Int, index: Int) -> Int64 {
        startNS + Int64(second) * 1_000_000_000 + Int64(index) * 1_000_000_000 / 130
    }

    static func writeNight(parent: URL, seconds: Int) throws -> URL {
        let writer = try SessionWriter(parent: parent, startNS: startNS, device: "SYNTHETIC NOT HUMAN", deviceID: "benchmark", clock: MacClock(), test: true)
        var windows = WindowAccumulator(startNS: startNS)
        for second in 0..<seconds {
            for index in 0..<sampleRate {
                let ns = sampleNS(second: second, index: index), received = ns + 2_000_000
                let uv = microvolts(index)
                try writer.row("ecg", ns: received, [String(ns), writer.time(ns), String(polarBaseNS + ns - startNS), String(uv), number(Double(uv) / 1000), String(received), "1", "sensor_relative_mac_anchor_estimated"])
            }
            // Battito a meta secondo: non cade mai sul confine di una finestra HRV di 300 s.
            let beat = startNS + Int64(second) * 1_000_000_000 + 500_000_000
            for window in windows.append(Beat(ns: beat, raw: 1024, accepted: true, reason: "candidate_only_not_verified_NN", segment: 1)) {
                try writer.window(window)
            }
            try writer.row("rr", ns: beat, [String(beat), writer.time(beat), "1024", "1000.000000", "60", String(beat), "true", "true", "candidate_only_not_verified_NN", "1", "cumulative_rr_mac_receipt_anchor_estimated"])
            try writer.row("hr", ns: beat, [String(beat), writer.time(beat), "60", "true", "1", "mac_notification_receipt"])
            if second % 5 == 0 {
                try writer.row("clock", ns: beat, [String(beat), writer.time(beat), String(beat), String(beat - startNS + 4_000_000_000_000), String(polarBaseNS + beat - startNS), "0", "1"])
            }
            if second > 0 && second % 1800 == 0 { try writer.event(beat, "synthetic_marker", "nota, con virgola") }
        }
        let end = startNS + Int64(seconds) * 1_000_000_000
        if let partial = windows.partial(endNS: end) { try writer.window(partial) }
        try writer.finish(end, status: "completed")
        return writer.directory
    }

    // MARK: Controlli (prima di qualsiasi tempo)

    static func expect(_ ok: Bool, _ message: String) throws {
        if !ok { throw BenchmarkError.failed(message) }
    }

    static func verify(root: URL, seconds: Int) throws {
        let summary = try SessionStore.scan(root: root)[0]
        let detail = try SessionStore.detail(for: summary)
        try expect(detail.rr.count == seconds, "RR: attesi \(seconds), letti \(detail.rr.count)")
        try expect(detail.pulseRate.count == seconds, "battiti HR: attesi \(seconds), letti \(detail.pulseRate.count)")
        let windows = (seconds + 299) / 300
        try expect(detail.hrv.count == windows, "finestre HRV: attese \(windows), lette \(detail.hrv.count)")
        for (label, from) in [("inizio", 0), ("fine", seconds - 30)] {
            let start = Date(timeIntervalSince1970: Double(startNS + Int64(from) * 1_000_000_000) / 1e9)
            let samples = try SessionStore.ecgWindow(folder: summary.folder, start: start, duration: 30)
            try expect(samples.count == 30 * sampleRate, "ECG 30 s \(label): attesi \(30 * sampleRate) campioni, letti \(samples.count)")
            for (i, sample) in samples.enumerated() where abs(sample.millivolts - Double(microvolts(i % sampleRate)) / 1000) > 1e-9 {
                throw BenchmarkError.failed("ECG 30 s \(label): valore diverso dal generato al campione \(i)")
            }
        }
    }

    struct FileStats: Equatable {
        let lines: Int
        let bytes: Int
        let hash: UInt64
    }

    static func fileStats(_ url: URL) throws -> FileStats {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var lines = 0, bytes = 0, hash: UInt64 = 14_695_981_039_346_656_037
        while let chunk = try handle.read(upToCount: 1 << 20), !chunk.isEmpty {
            bytes += chunk.count
            for byte in chunk {
                if byte == 10 { lines += 1 }
                hash = (hash ^ UInt64(byte)) &* 1_099_511_628_211
            }
        }
        return FileStats(lines: lines, bytes: bytes, hash: hash)
    }

    static func folderStats(_ folder: URL) throws -> [String: FileStats] {
        var result: [String: FileStats] = [:]
        for url in try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) {
            result[url.lastPathComponent] = try fileStats(url)
        }
        return result
    }

    static func verifyShift(source: URL) throws {
        let before = try folderStats(source)
        let shifted = try TimeShiftProcessor.createShiftedCopy(source: source, targetStart: Date(timeIntervalSince1970: Double(startNS + shiftNS) / 1e9))
        defer { try? FileManager.default.removeItem(at: shifted) }
        try expect(try folderStats(source) == before, "la sessione originale è cambiata durante la copia")
        let copy = try folderStats(shifted)
        let csvNames = before.keys.filter { $0.hasSuffix(".csv") }
        try expect(Set(copy.keys.filter { $0.hasSuffix(".csv") }) == Set(csvNames), "la copia ha file CSV diversi dall'originale")
        for name in csvNames {
            try expect(copy[name]?.lines == before[name]?.lines, "copia: \(name) ha \(copy[name]?.lines ?? -1) righe, originale \(before[name]?.lines ?? -1)")
        }
    }

    // MARK: Parte principale

    static func benchmark(_ args: [String]) throws {
        guard args.count >= 2, let hours = Double(args[0]), hours.isFinite, hours > 0 else {
            throw BenchmarkError.failed("durata non valida: indica un numero di ore maggiore di zero")
        }
        let seconds = Int((hours * 3600).rounded())
        guard seconds >= 60 else { throw BenchmarkError.failed("durata minima: 1 minuto") }
        let work = URL(fileURLWithPath: args[1], isDirectory: true)
        let keep = args.count > 2 ? URL(fileURLWithPath: args[2], isDirectory: true) : nil
        let required = max(200_000_000, Int64(hours * 170_000_000))
        let attributes = try FileManager.default.attributesOfFileSystem(forPath: work.path)
        let free = (attributes[.systemFreeSize] as? NSNumber)?.int64Value ?? 0
        guard free >= required else {
            throw BenchmarkError.failed("spazio libero insufficiente: servono circa \(required / 1_000_000) MB, disponibili \(free / 1_000_000) MB")
        }

        let fm = FileManager.default
        var writes: [(Double, Int)] = []
        for i in 1...repetitions {
            let dir = work.appendingPathComponent("write-\(i)", isDirectory: true)
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            writes.append(try child(["write", dir.path, String(seconds)]))
            if i > 1 { try fm.removeItem(at: dir) }
        }
        let root = work.appendingPathComponent("write-1", isDirectory: true)
        try verify(root: root, seconds: seconds)
        let session = try SessionStore.scan(root: root)[0].folder
        let bytes = try fm.contentsOfDirectory(at: session, includingPropertiesForKeys: [.fileSizeKey])
            .reduce(0) { $0 + ((try? $1.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0) }

        let shiftRoot = work.appendingPathComponent("shift", isDirectory: true)
        let shiftSource = shiftRoot.appendingPathComponent("night", isDirectory: true)
        try hardLinkedCopy(of: session, to: shiftSource)
        try verifyShift(source: shiftSource)

        let many = work.appendingPathComponent("many", isDirectory: true)
        for i in 0..<30 { try hardLinkedCopy(of: session, to: many.appendingPathComponent("night-\(i)", isDirectory: true)) }

        let lastStart = startNS + Int64(seconds - 30) * 1_000_000_000
        let rows: [(String, [(Double, Int)])] = [
            ("Scrittura della notte", writes),
            ("Scansione, 1 sessione", try repeated(["scan", root.path])),
            ("Scansione, 30 sessioni", try repeated(["scan", many.path])),
            ("Dettaglio sessione", try repeated(["detail", root.path])),
            ("ECG 30 s, inizio", try repeated(["ecg", session.path, String(startNS)])),
            ("ECG 30 s, fine", try repeated(["ecg", session.path, String(lastStart)])),
            ("Copia con orario spostato", try repeated(["shift", shiftSource.path, String(startNS + shiftNS)])),
        ]

        print("Notte sintetica: \(seconds) secondi (\(hours) ore)")
        print("Dimensione sessione: \(bytes) byte (\(String(format: "%.1f", Double(bytes) / 1e6)) MB)")
        print("Controlli: superati (RR, battiti HR, finestre HRV, ECG 30 s a inizio e fine, copia con orario spostato)")
        print("Ripetizioni: \(repetitions), ciascuna in un processo separato")
        print("")
        print("Operazione".padding(toLength: 28, withPad: " ", startingAt: 0) + "Prima (ms)  Mediana (ms)  Massimo (ms)  Picco memoria (MB)")
        for (label, values) in rows {
            let ms = values.map(\.0).sorted()
            let mb = Double(values.map(\.1).max() ?? 0) / 1e6
            let line = label.padding(toLength: 28, withPad: " ", startingAt: 0)
            print(line + String(format: "%10.1f  %12.1f  %12.1f  %17.1f", values[0].0, ms[ms.count / 2], ms[ms.count - 1], mb))
        }

        if let keep {
            try fm.createDirectory(at: keep, withIntermediateDirectories: true)
            try fm.moveItem(at: session, to: keep.appendingPathComponent(session.lastPathComponent, isDirectory: true))
            print("Sessione conservata nella cartella indicata.")
        }
    }

    static func hardLinkedCopy(of session: URL, to destination: URL) throws {
        try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
        for file in try FileManager.default.contentsOfDirectory(at: session, includingPropertiesForKeys: nil) {
            try FileManager.default.linkItem(at: file, to: destination.appendingPathComponent(file.lastPathComponent))
        }
    }

    static func repeated(_ args: [String]) throws -> [(Double, Int)] {
        try (1...repetitions).map { _ in try child(args) }
    }

    static func child(_ args: [String]) throws -> (Double, Int) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
        process.arguments = ["--measure"] + args
        let output = Pipe()
        process.standardOutput = output
        try process.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let fields = (String(data: data, encoding: .utf8) ?? "").split(whereSeparator: { $0.isWhitespace })
        guard process.terminationStatus == 0, fields.count == 2, let ms = Double(fields[0]), let bytes = Int(fields[1]) else {
            throw BenchmarkError.failed("la misura \(args[0]) non è riuscita")
        }
        return (ms, bytes)
    }

    // MARK: Processo di misura: esegue una sola operazione e stampa "millisecondi byte_di_picco"

    static func measure(_ args: [String]) throws {
        let ms: Double
        switch args[0] {
        case "write":
            ms = try timed { _ = try writeNight(parent: URL(fileURLWithPath: args[1], isDirectory: true), seconds: Int(args[2])!) }
        case "scan":
            ms = try timed { _ = try SessionStore.scan(root: URL(fileURLWithPath: args[1], isDirectory: true)) }
        case "detail":
            let summary = try SessionStore.scan(root: URL(fileURLWithPath: args[1], isDirectory: true))[0]
            ms = try timed { _ = try SessionStore.detail(for: summary) }
        case "ecg":
            let start = Date(timeIntervalSince1970: Double(Int64(args[2])!) / 1e9)
            ms = try timed { _ = try SessionStore.ecgWindow(folder: URL(fileURLWithPath: args[1], isDirectory: true), start: start, duration: 30) }
        case "shift":
            let target = Date(timeIntervalSince1970: Double(Int64(args[2])!) / 1e9)
            var output: URL?
            ms = try timed { output = try TimeShiftProcessor.createShiftedCopy(source: URL(fileURLWithPath: args[1], isDirectory: true), targetStart: target) }
            if let output { try FileManager.default.removeItem(at: output) }
        default:
            throw BenchmarkError.failed("misura sconosciuta: \(args[0])")
        }
        var usage = rusage()
        getrusage(RUSAGE_SELF, &usage)
        print("\(ms) \(Int(usage.ru_maxrss))")
    }

    static func timed(_ body: () throws -> Void) throws -> Double {
        let started = Date()
        try body()
        return Date().timeIntervalSince(started) * 1000
    }
}
