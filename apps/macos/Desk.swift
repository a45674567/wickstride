import Foundation
import SwiftUI

struct Trace: Decodable, Sendable {
    let kind, label: String
    let values: [Double?]
    func color(_ index: Int) -> Color {
        let palette: [Color] = [.purple, .teal, .pink, .blue, .indigo, .orange]
        return palette[index % palette.count]
    }
}

struct Report: Decodable, Sendable {
    let version: Int
    let lines: [Trace]
    let summary: String
}

struct Study: Encodable, Sendable {
    let symbol: String
    let minutes: Int
    let closed: Bool
    let range: Int
    let bars: [Candle]
    let script: String
    let peers: [[Candle]]
}

extension Engine {
    static func query<T: Decodable>(_ command: String, _ input: Data?, as type: T.Type) throws -> T {
        let child = process()
        child.arguments = [command]
        let output = Pipe(), source = Pipe()
        child.standardOutput = output
        child.standardError = output
        child.standardInput = source
        try child.run()
        // Rust consumes the entire request before emitting its response.
        let writer = source.fileHandleForWriting
        do {
            if let input { try writer.write(contentsOf: input) }
            try writer.close()
        } catch {
            try? writer.close()
            if child.isRunning { child.terminate() }
            throw error
        }
        let bytes = output.fileHandleForReading.readDataToEndOfFile()
        child.waitUntilExit()
        guard child.terminationStatus == 0 else {
            throw NSError(domain: "Wickstride", code: 3, userInfo: [
                NSLocalizedDescriptionKey: String(decoding: bytes.prefix(512), as: UTF8.self)])
        }
        return try JSONDecoder().decode(type, from: bytes)
    }
    static func evaluate(_ study: Study) throws -> Report {
        let report = try query("--chart-study", JSONEncoder().encode(study), as: Report.self)
        guard report.version == 1, report.lines.allSatisfy({ $0.values.count == min(study.range,study.bars.count) })
        else { throw CocoaError(.fileReadCorruptFile) }
        return report
    }
}

// Serializing evaluations bounds the number of children while dragging replay.
private actor Evaluator {
    func run(_ input: Study) throws -> Report {
        try Task.checkCancellation()
        return try Engine.evaluate(input)
    }
}

struct Peer: Sendable {
    let name: String
    let bars: [Candle]
    let lookup: [Int64:Candle]
    init(_ name: String, _ bars: [Candle]) {
        self.name = name
        self.bars = bars
        lookup = Dictionary(uniqueKeysWithValues: bars.map { ($0.time, $0) })
    }
}

enum LayoutChoice: String, CaseIterable {
    case single = "Single", columns = "Columns", rows = "Rows", grid = "Grid"
    var count: Int { self == .single ? 0 : self == .grid ? 3 : 1 }
}

@MainActor final class Desk: ObservableObject {
    @Published var layout = LayoutChoice.single
    @Published var compare = false
    @Published var names: [String] = []
    @Published var peers: [Peer] = []
    @Published var message = ""
    @Published var script = ""
    @Published var report: Report?
    @Published var revision = 0
    private var loading: Task<Void,Never>?
    private let evaluator = Evaluator()

    func reload(_ request: Request) {
        loading?.cancel()
        peers = []
        message = ""
        report = nil
        revision += 1
        let tickers = names
        guard !tickers.isEmpty else { return }
        message = "Loading linked charts…"
        loading = Task {
            do {
                var result: [Peer] = []
                for name in tickers {
                    try Task.checkCancellation()
                    let peer = Request(source: request.source, symbol: name, minutes: request.minutes)
                    let rows = try await Task.detached { try Engine.read(peer) }.value
                    // Exclude the still-forming network candle from peer snapshots.
                    result.append(Peer(name, request.source == "Demo" ? rows : Array(rows.dropLast())))
                }
                try Task.checkCancellation()
                peers = result
                message = request.source == "Demo" ? "" : "Peers are snapshots · Refresh to update"
                revision += 1
            } catch {
                if !Task.isCancelled { message = "Linked charts · " + error.localizedDescription }
            }
        }
    }

    func update(_ request: Request, prefix: [Candle], range: Int, closed: Bool) async {
        report = nil
        let linked = compare ? peers : []
        guard !prefix.isEmpty, !script.isEmpty || !linked.isEmpty else { return }
        let study = Study(symbol:request.symbol, minutes:request.minutes, closed:closed,
                          range:range, bars:prefix, script:script, peers:linked.map(\.bars))
        do {
            try await Task.sleep(for: .milliseconds(70))
            let result = try await evaluator.run(study)
            try Task.checkCancellation()
            report = result
        } catch {
            if !Task.isCancelled { report = Report(version:1,lines:[],summary:error.localizedDescription) }
        }
    }
}

struct LayoutSheet: View {
    @ObservedObject var desk: Desk
    let request: Request
    @Environment(\.dismiss) private var dismiss
    @State private var layout = LayoutChoice.single
    @State private var compare = false
    @AppStorage("linkedTickers") private var saved = "ETHUSDT, SOLUSDT, BNBUSDT"
    @State private var text = ""
    @State private var error = ""
    private func apply() {
        let names = text.uppercased().split(separator:",").map { $0.trimmingCharacters(in:.whitespacesAndNewlines) }
        let used = compare ? names : Array(names.prefix(layout.count))
        guard used.count >= layout.count, used.count <= 3, !compare || !used.isEmpty,
              Set(used).count == used.count, !used.contains(request.symbol),
              used.allSatisfy({ $0.range(of:"^[A-Z0-9./_-]{1,32}$", options:.regularExpression) != nil })
        else { error = "Enter distinct tickers, excluding " + request.symbol + "."; return }
        if !used.isEmpty { saved = text }
        desk.layout = layout
        desk.compare = compare
        desk.names = used
        desk.reload(request)
        dismiss()
    }
    var body: some View {
        VStack(alignment:.leading,spacing:16) {
            Text("Linked charts").font(.title2.bold())
            Picker("Layout", selection:$layout) {
                ForEach(LayoutChoice.allCases,id:\.self) { item in Text(item.rawValue).tag(item) }
            }.pickerStyle(.segmented)
            Toggle("Compare returns on " + request.symbol, isOn:$compare)
            if layout != .single || compare {
                TextField("Peer tickers", text:$text).textFieldStyle(.roundedBorder)
                Text("Enter up to three comma-separated tickers. Columns and Rows use the first peer. Grid uses three. Compare overlays every listed peer, rebased to the first shared close.")
                Text("Each peer requests a \(request.source) snapshot. Provider fees may apply.")
                    .foregroundStyle(.secondary)
            }
            if !error.isEmpty { Text(error).foregroundStyle(.red) }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Apply") { apply() }.keyboardShortcut(.defaultAction)
            }
        }.padding(24).frame(width:480)
        .onAppear { layout=desk.layout; compare=desk.compare; text=desk.names.isEmpty ? saved : desk.names.joined(separator:", ") }
    }
}

struct PineSheet: View {
    @ObservedObject var desk: Desk
    @Environment(\.dismiss) private var dismiss
    @AppStorage("pineDraft") private var draft = "//@version=6\nindicator(\"Fast EMA\", overlay=true)\nplot(ta.ema(close, 9))"
    @State private var library: [String:String] = [:]
    @State private var error = ""
    @State private var pending: String?
    var body: some View {
        VStack(alignment:.leading,spacing:12) {
            HStack {
                Text("Pine editor").font(.title2.bold())
                Spacer()
                Menu("Examples") {
                    ForEach(library.keys.sorted(),id:\.self) { key in
                        Button(key) { pending = key }
                    }
                }.frame(width:150).disabled(library.isEmpty)
            }
            Text("Draft saved locally · Only run trusted scripts. Run applies to the primary chart through the replay cursor.")
                .foregroundStyle(.secondary)
            TextEditor(text:$draft).font(.system(.body,design:.monospaced))
                .accessibilityLabel("Pine source").border(Color.secondary.opacity(0.35))
            if !error.isEmpty { Text(error).foregroundStyle(.red) }
            if let summary = desk.report?.summary { Text(summary).textSelection(.enabled).lineLimit(4) }
            HStack {
                Button("Remove Study") { desk.script=""; desk.revision += 1; dismiss() }.disabled(desk.script.isEmpty)
                Spacer()
                Text("\(draft.utf8.count) / 128000 bytes").foregroundStyle(.secondary)
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Run") { desk.script=draft; desk.revision += 1; dismiss() }
                    .keyboardShortcut(.return,modifiers:.command)
                    .disabled(draft.utf8.count>128000 || draft.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty)
            }
        }.padding(20).frame(minWidth:620,minHeight:420).frame(idealWidth:760,idealHeight:540)
        .confirmationDialog("Replace the saved draft?",isPresented:Binding(get:{pending != nil},set:{if !$0 { pending=nil }}),titleVisibility:.visible) {
            if let name = pending { Button("Load " + name) { draft=library[name] ?? draft } }
        }
        .task {
            do { library = try await Task.detached {
                try Engine.query("--pine-library", nil, as: [String:String].self)
            }.value } catch { self.error = error.localizedDescription }
        }
    }
}

struct ChartBoard: View {
    @ObservedObject var desk: Desk
    let symbol: String
    let bars: [Candle]
    let average: String
    let lineMode: Bool
    @Binding var hovered: Int?

    @ViewBuilder private func tile(_ index: Int) -> some View {
        let peer = index == 0 ? nil : desk.peers[index-1]
        let cursor = hovered.flatMap { bars.indices.contains($0) ? bars[$0] : nil } ?? bars.last
        VStack(alignment:.leading,spacing:4) {
            if let peer {
                let selected = cursor.flatMap { peer.lookup[$0.time] }
                Text(peer.name + "   " + number(selected?.close)).font(.headline.monospacedDigit())
            } else if desk.layout != .single {
                Text(symbol + "   " + number(cursor?.close)).font(.headline.monospacedDigit())
            }
            MarketPlot(bars:bars,average:average,lineMode:lineMode,hovered:$hovered,
                       peer:peer,lines:index == 0 ? desk.report?.lines ?? [] : [])
        }.frame(maxWidth:.infinity,maxHeight:.infinity)
    }
    @ViewBuilder private var plots: some View {
        if desk.peers.count < desk.layout.count { tile(0) }
        else {
            switch desk.layout {
            case .single: tile(0)
            case .rows: VStack { tile(0); Divider(); tile(1) }
            case .columns: HStack { tile(0); Divider(); tile(1) }
            case .grid:
                VStack {
                    HStack { tile(0); Divider(); tile(1) }
                    Divider()
                    HStack { tile(2); Divider(); tile(3) }
                }
            }
        }
    }
    var body: some View {
        VStack(alignment:.leading,spacing:6) {
            if !desk.message.isEmpty { Text(desk.message).font(.callout).textSelection(.enabled) }
            if let report = desk.report {
                Text(report.summary).font(.callout.monospacedDigit()).textSelection(.enabled)
                    .lineLimit(2).help(report.summary)
                if !report.lines.isEmpty {
                    ScrollView(.horizontal) {
                        HStack(spacing:16) {
                            ForEach(report.lines.indices,id:\.self) { i in
                                let trace = report.lines[i]
                                let name = trace.kind == "peer" && desk.peers.indices.contains(i) ? desk.peers[i].name + " " : ""
                                let j = hovered ?? (trace.values.count-1)
                                let point = trace.values.indices.contains(j) ? trace.values[j] : nil
                                HStack(spacing:4) {
                                    Image(systemName:trace.kind == "peer" ? "line.diagonal" : "circle.fill")
                                        .foregroundStyle(trace.color(i))
                                    Text(name + trace.label + (trace.kind == "peer" ? "" : "  " + number(point)))
                                }
                            }
                        }.font(.caption.monospacedDigit())
                    }.frame(height:22)
                }
            }
            plots
        }
    }
}
