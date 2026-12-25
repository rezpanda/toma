// Toca el AU instalado con AVAudioEngine en modo offline, el motor de Logic y GarageBand: le pone una toma en su estado,
// como al abrir un proyecto, manda unas notas y guarda lo que sale.
//   swiftc -O tools/au_play.swift -o target/au_play
//   target/au_play CARPETA SALIDA.wav [nota:velocity,…]
import AVFoundation
import AudioToolbox

func fail(_ s: String) -> Never { FileHandle.standardError.write("error: \(s)\n".data(using: .utf8)!); exit(1) }
func fourcc(_ s: String) -> OSType { s.utf8.reduce(0) { ($0 << 8) | OSType($1) } }

let args = CommandLine.arguments
guard args.count >= 3 else { fail("uso: au_play CARPETA SALIDA.wav [nota:velocity,…]") }
let notes = (args.count > 3 ? args[3] : "36:100").split(separator: ",").map { $0.split(separator: ":").map { UInt8($0)! } }

let desc = AudioComponentDescription(componentType: fourcc("aumu"), componentSubType: fourcc("AtSm"),
                                     componentManufacturer: fourcc("Rzpd"), componentFlags: 0, componentFlagsMask: 0)
let format = AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2)!

/// Un motor offline con el AU; con `state`, el de un proyecto guardado.
func rig(_ state: [String: Any]?) throws -> (AVAudioEngine, AVAudioUnitMIDIInstrument) {
    let synth = AVAudioUnitMIDIInstrument(audioComponentDescription: desc)
    let engine = AVAudioEngine()
    engine.attach(synth)
    engine.connect(synth, to: engine.mainMixerNode, format: format)
    try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 512)
    try engine.start()
    // después de arrancar: clap-wrapper no acepta estado antes de inicializar el AU
    if let state { synth.auAudioUnit.fullState = state }
    return (engine, synth)
}

// el estado completo solo sale de un AU en marcha
guard let first = try? rig(nil) else { fail("el AU no arranca") }
guard var state = first.1.auAudioUnit.fullState else { fail("el AU no da estado") }
print("estado: \(state.keys.sorted())")
var placed = false
for (k, v) in state {
    // el estado CLAP de nih-plug: 8 bytes con la longitud y el JSON
    guard let d = v as? Data, d.count > 8, var json = try? JSONSerialization.jsonObject(with: d.dropFirst(8)) as? [String: Any],
          var fields = json["fields"] as? [String: String], let take = fields["take"]?.data(using: .utf8),
          var t = try? JSONSerialization.jsonObject(with: take) as? [String: Any] else { continue }
    t["folder"] = args[1]
    fields["take"] = String(data: try! JSONSerialization.data(withJSONObject: t), encoding: .utf8)
    json["fields"] = fields
    let body = try! JSONSerialization.data(withJSONObject: json)
    state[k] = withUnsafeBytes(of: UInt64(body.count).littleEndian) { Data($0) } + body
    placed = true
}
guard placed else { fail("no encuentro la toma dentro del estado") }
first.0.stop()

do {
    let (engine, synth) = try rig(state)
    Thread.sleep(forTimeInterval: 3) // lo que tarda en cortar la toma
    print("latencia: \(String(format: "%.2f", synth.auAudioUnit.latency * 1000)) ms")
    var out: AVAudioFile? = try AVAudioFile(forWriting: URL(fileURLWithPath: args[2]), settings: format.settings)
    let buf = AVAudioPCMBuffer(pcmFormat: engine.manualRenderingFormat, frameCapacity: 512)!
    var peak: Float = 0
    for block in 0..<(94 * (notes.count + 2)) {
        if block % 94 == 0, block / 94 < notes.count { let n = notes[block / 94]; synth.startNote(n[0], withVelocity: n[1], onChannel: 0) }
        guard try engine.renderOffline(512, to: buf) == .success else { fail("render") }
        for c in 0..<2 { for i in 0..<Int(buf.frameLength) { peak = max(peak, abs(buf.floatChannelData![c][i])) } }
        try out!.write(from: buf)
    }
    engine.stop()
    out = nil // cierra el WAV
    print("pico: \(String(format: "%.1f", 20 * log10(max(peak, 1e-9)))) dBFS")
    exit(peak > 1e-4 ? 0 : 1)
} catch { fail("\(error)") }
