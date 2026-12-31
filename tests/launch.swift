// Exercise normal GPUI launch, command-line media, profile import and graceful quit.
import AppKit
import Foundation

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let fixture = root.appendingPathComponent("target/fixtures/电影 2.mkv")
let home = root.appendingPathComponent("target/launch-\(UUID().uuidString)")
let base = home.appendingPathComponent("Library/Application Support")
let old = base.appendingPathComponent("Ember/library.json")
let current = base.appendingPathComponent("Xplayer/library.json")
try FileManager.default.createDirectory(at: old.deletingLastPathComponent(), withIntermediateDirectories: true)
let original = Data(#"{"volume":32,"custom_keys":{"j":"space"},"recent":["old.mkv"]}"#.utf8)
try original.write(to: old)
let app = Process()
app.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
app.arguments = [fixture.path]
var env = ProcessInfo.processInfo.environment
env["HOME"] = home.path
env["XPLAYER_DATA"] = nil
env["XPLAYER_SMOKE_DIR"] = nil
env["XPLAYER_NULL_AUDIO"] = "1"
env["XPLAYER_DEBUG"] = "1"
let log = home.appendingPathComponent("launch.log")
FileManager.default.createFile(atPath: log.path, contents: nil)
let output = try FileHandle(forWritingTo: log)
app.standardOutput=output
app.standardError=output
app.environment = env
try app.run()
print("Testing",home.lastPathComponent,app.processIdentifier)
defer { if app.isRunning { app.terminate() } }
RunLoop.current.run(until:Date(timeIntervalSinceNow:5))
guard app.isRunning,
      let running = NSRunningApplication(processIdentifier: app.processIdentifier),
      running.bundleIdentifier == "local.xplayer.player",
      running.isFinishedLaunching, running.terminate() else {
    app.terminate(); print("Launch check failed");exit(1)
}
for _ in 0..<100 where app.isRunning { RunLoop.current.run(until:Date(timeIntervalSinceNow:0.1)) }
print("Finished",!app.isRunning, "exit",app.isRunning ? -1 : app.terminationStatus)
guard !app.isRunning, app.terminationStatus == 0,
      try Data(contentsOf: old) == original,
      let profile = try JSONSerialization.jsonObject(with: Data(contentsOf: current)) as? [String: Any],
      profile["volume"] as? Double == 32,
      (profile["custom_keys"] as? [String:String])?["j"] == "space",
      (profile["recent"] as? [String])?.prefix(2) == [fixture.path,"old.mkv"],
      let time = (profile["positions"] as? [String:Double])?[fixture.path], time >= 3 else {
    if app.isRunning {app.terminate()}; print("Profile check failed");exit(2)
}
print("PASS", home.lastPathComponent, "normal launch, profile import and quit at", time)
