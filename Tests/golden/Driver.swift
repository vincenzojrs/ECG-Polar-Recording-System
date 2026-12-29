
// Prova di confronto: accodato a una copia di Sources/PolarPAP.swift da golden.command,
// così l'estensione vede i membri privati. L'orologio è finto (FakeTime).

/// Senza una fascia vera la caratteristica del battito risulta solo "non notificata".
final class FakeHeartRate: CBMutableCharacteristic, @unchecked Sendable {
    override var isNotifying: Bool { true }
}

extension Recorder {
    func golden(_ verb: String, _ argument: String, parent: URL) throws {
        func packet() -> Data {
            Data(stride(from: 0, to: argument.count, by: 2).map {
                let start = argument.index(argument.startIndex, offsetBy: $0)
                return UInt8(argument[start...argument.index(after: start)], radix: 16)!
            })
        }
        switch verb {
        case "connect":
            // Ciò che fa didConnect, che richiede un CBPeripheral.
            connected = true; resetTransport(); connectionSegment += 1
            deviceName = "SYNTHETIC H10"; ecgStarted = true
            connectedAt = Double(FakeTime.elapsed) / 1e9
            hrChar = FakeHeartRate(type: Self.hrID, properties: .notify, value: nil, permissions: .readable)
            event("connected", "\(deviceName); segment=\(connectionSegment)")
        case "ecg": try consumeECG(ECGFrame.decode(packet()))
        case "hr": try consumeHR(HRPacket.decode(packet()))
        case "firmware":
            // Come nel ramo 2A26 di didUpdateValueFor.
            let data = Data(argument.replacingOccurrences(of: "\\0", with: "\0").utf8)
            deviceFirmware = (String(data: data, encoding: .utf8) ?? "unknown").trimmingCharacters(in: .controlCharacters)
            event("firmware", deviceFirmware)
        case "start":
            parentFolder = parent; startRecording()
            precondition(recording, "registrazione non avviata: \(errorText ?? "")")
        case "wall": FakeTime.wallOffset = Int64(argument)! * 1_000_000
        case "disconnect": lostConnection(argument)
        case "stop": stopRecording()
        default: fatalError("azione sconosciuta: \(verb)")
        }
    }
    func goldenTick() {
        // Il ramo di tick() sul collegamento senza ECG pronto richiede un CBPeripheral:
        // stessa condizione sull'orologio finto, nello stesso ordine. La disconnessione
        // che l'app farebbe subito dopo non è riprodotta.
        if let connectedAt, !ecgReady, Double(FakeTime.elapsed) / 1e9 - connectedAt > 35 {
            self.connectedAt = nil; transportError("Connection setup timed out; retrying.")
        }
        tick()
    }
}

@main struct Golden {
    static func main() throws {
        let args = CommandLine.arguments
        // Copia con scarto di circa -150 s della sessione appena prodotta;
        // "filter" aggiunge il filtro degli R-R che tornano indietro.
        if args[1] == "shift" || args[1] == "filter" {
            let source = URL(fileURLWithPath: args[2], isDirectory: true)
            let data = try Data(contentsOf: source.appendingPathComponent("session.json"))
            let metadata = try JSONSerialization.jsonObject(with: data) as! [String: Any]
            let start = Double(metadata["start_unix_ns"] as! String)! / 1e9
            print(try TimeShiftProcessor.createShiftedCopy(source: source, targetStart: Date(timeIntervalSince1970: start - 150), dropBackwardRR: args[1] == "filter").path)
            return
        }
        let lines = try String(contentsOfFile: args[1], encoding: .utf8).split(separator: "\n")
        let parent = URL(fileURLWithPath: args[2], isDirectory: true)
        let recorder = Recorder()
        var nextTick: Int64 = 200
        for line in lines {
            let parts = line.split(separator: " ", maxSplits: 2).map(String.init)
            let ms = Int64(parts[0])!
            while nextTick <= ms {
                FakeTime.elapsed = nextTick * 1_000_000; recorder.goldenTick(); nextTick += 200
            }
            FakeTime.elapsed = ms * 1_000_000
            try recorder.golden(parts[1], parts.count > 2 ? parts[2] : "", parent: parent)
        }
        precondition(recorder.errorText == nil || recorder.errorText == "Connection setup timed out; retrying.", recorder.errorText ?? "")
        print(recorder.lastFolder!.path)
    }
}
