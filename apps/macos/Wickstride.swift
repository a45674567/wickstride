import SwiftUI
import Combine
import Foundation
import AppKit

struct Candle: Decodable, Sendable {
    let time: Int64
    let open, high, low, close, volume: Double
    let ema, sma, rsi: Double?
    var stamp: String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(secondsFromGMT: 0)
        f.dateFormat = "dd MMM HH:mm"
        return f.string(from: Date(timeIntervalSince1970: Double(time) / 1000))
    }
}

struct Request: Equatable, Sendable {
    var source = "Demo"
    var symbol = "BTCUSDT"
    var minutes = 5
}

struct Snapshot: Decodable, Sendable {
    let version, minutes: Int
    let symbol, source: String
    let bars: [Candle]
    let status: String?

    static func decode(_ bytes: Data, for request: Request, streaming: Bool) throws -> Snapshot {
        let result = try JSONDecoder().decode(Snapshot.self, from: bytes)
        guard result.version == 1, result.symbol == request.symbol, result.source == request.source,
              result.minutes == request.minutes, streaming ? result.status?.isEmpty == false : !result.bars.isEmpty
        else { throw CocoaError(.fileReadCorruptFile) }
        return result
    }
}

enum Engine {
    static func process() -> Process {
        let p = Process()
        p.executableURL = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("wickstride")
        return p
    }
    static func read(_ request: Request) throws -> [Candle] {
        let process = process()
        process.arguments = ["--chart-data", "--", request.source, request.symbol, String(request.minutes)]
        let output = Pipe()
        // Rust writes a single JSON document on success or a short diagnostic on failure.
        process.standardOutput = output
        process.standardError = output
        try process.run()
        let bytes = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            let message = String(decoding: bytes.prefix(512), as: UTF8.self)
            throw NSError(domain: "Wickstride", code: 1, userInfo: [NSLocalizedDescriptionKey: message.isEmpty ? "Chart request failed." : message])
        }
        return try Snapshot.decode(bytes, for: request, streaming: false).bars
    }
}

// Start and cancel on the UI thread. Only the reader touches the pipe.
final class LiveSession: @unchecked Sendable {
    private let request: Request
    private let process = Engine.process()
    private let output = Pipe()

    init(_ request: Request) throws {
        self.request = request
        process.arguments = ["--chart-stream", "--", request.source, request.symbol, String(request.minutes)]
        process.standardOutput = output
        process.standardError = output
        try process.run()
    }

    func stop() {
        if process.isRunning { process.terminate() }
    }

    func readFrames(_ accept: (Snapshot) -> Void) throws {
        defer { stop() }
        let reader = output.fileHandleForReading
        var pending = Data()
        while true {
            let chunk = autoreleasepool { reader.availableData }
            if chunk.isEmpty { break }
            pending.append(chunk)
            while let newline = pending.firstIndex(of: 10) {
                let line = pending[..<newline]
                pending.removeSubrange(...newline)
                if line.starts(with: "wickstride: ".utf8) {
                    throw NSError(domain: "Wickstride", code: 2, userInfo: [
                        NSLocalizedDescriptionKey: String(decoding: line.prefix(512), as: UTF8.self)])
                }
                try autoreleasepool {
                    accept(try Snapshot.decode(line, for: request, streaming: true))
                }
            }
        }
        process.waitUntilExit()
        guard pending.isEmpty, process.terminationStatus == 0 else { throw CocoaError(.fileReadUnknown) }
    }
}

func number(_ value: Double?) -> String {
    guard let v = value else { return "—" }
    return v.formatted(.number.precision(.fractionLength(abs(v) < 10 ? 5 : 2)))
}

struct MarketPlot: View {
    let bars: [Candle]
    let average: String
    let lineMode: Bool
    @Binding var hovered: Int?
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        GeometryReader { geo in
            Canvas { ctx, size in
                guard let first = bars.first, let last = bars.last else { return }
                let w = max(1, size.width - 96), h = max(1, size.height - 44)
                let priceHeight = h * 0.8
                let dx = w / CGFloat(bars.count)
                let volumes = max(1, bars.map(\.volume).max() ?? 1)
                let avgs: [Double?] = bars.map { average == "EMA 20" ? $0.ema : average == "SMA 50" ? $0.sma : nil }
                let values = avgs.compactMap { $0 }
                let low = min(bars.map(\.low).min()!, values.min() ?? first.low)
                let high = max(bars.map(\.high).max()!, values.max() ?? first.high)
                let pad = max((high-low)*0.06, abs(low)*0.00001, 0.000001)
                let span = high-low+pad*2
                func x(_ i: Int) -> CGFloat { (CGFloat(i)+0.5)*dx }
                func y(_ v: Double) -> CGFloat { 10 + priceHeight * CGFloat((high+pad-v)/span) }
                func segment(_ a: CGPoint, _ b: CGPoint, _ color: Color) {
                    var path = Path()
                    path.move(to: a)
                    path.addLine(to: b)
                    ctx.stroke(path, with: .color(color), lineWidth: 1)
                }
                func label(_ s: String, _ at: CGPoint, _ anchor: UnitPoint) {
                    ctx.draw(Text(s).font(.caption.monospacedDigit()).foregroundColor(.secondary), at: at, anchor: anchor)
                }
                for j in 0...4 {
                    let v = low-pad+span*Double(j)/4
                    segment(CGPoint(x: 0,y: y(v)), CGPoint(x: w,y: y(v)), Color.secondary.opacity(0.2))
                    label(number(v), CGPoint(x: size.width-2,y: y(v)), .trailing)
                }
                var price = Path(), study = Path()
                var started = false
                for (i, b) in bars.enumerated() {
                    let up = b.close >= b.open
                    let color: Color = up ? (scheme == .dark ? .mint : Color(red: 0,green: 0.48,blue: 0.39)) : (scheme == .dark ? .pink : .red)
                    let p = CGPoint(x:x(i),y:y(b.close))
                    if i == 0 { price.move(to:p) } else { price.addLine(to:p) }
                    if !lineMode {
                        segment(CGPoint(x:x(i),y:y(b.low)), CGPoint(x:x(i),y:y(b.high)), color)
                        let body = CGRect(x:x(i)-dx*0.34, y:min(y(b.open),p.y), width:max(1,dx*0.68), height:max(1,abs(y(b.open)-p.y)))
                        if up && dx > 4 { ctx.stroke(Path(body),with:.color(color),lineWidth:1.25) }
                        else { ctx.fill(Path(body),with:.color(color)) }
                    }
                    let vh = h * 0.15 * CGFloat(b.volume/volumes)
                    ctx.fill(Path(CGRect(x:x(i)-dx*0.34, y:h+12-vh, width:max(1,dx*0.68), height:vh)), with:.color(color.opacity(0.48)))
                    if let v = avgs[i] {
                        let point = CGPoint(x:x(i),y:y(v))
                        if started { study.addLine(to:point) } else { study.move(to:point); started = true }
                    }
                }
                if lineMode { ctx.stroke(price, with:.color(.accentColor),lineWidth:2) }
                ctx.stroke(study, with:.color(.orange),lineWidth:1.7)
                if let i = hovered, bars.indices.contains(i) {
                    segment(CGPoint(x:x(i),y:10),CGPoint(x:x(i),y:h+12),.secondary)
                    ctx.fill(Path(ellipseIn:CGRect(x:x(i)-4,y:y(bars[i].close)-4,width:8,height:8)),with:.color(.primary))
                }
                label(first.stamp,CGPoint(x:0,y:size.height-4),.bottomLeading)
                label(last.stamp+" UTC",CGPoint(x:w,y:size.height-4),.bottomTrailing)
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                if case let .active(position) = phase, position.x < geo.size.width-96 {
                    hovered = min(bars.count-1, max(0,Int(position.x / max(1,geo.size.width-96) * CGFloat(bars.count))))
                } else { hovered = nil }
            }
            .accessibilityLabel("Price and volume across \(bars.count) bars, UTC")
        }
    }
}

struct Markets: View {
    @State private var request = Request()
    @State private var ticker = ""
    @State private var bars: [Candle] = []
    @State private var errorText = ""
    @State private var busy = false
    @State private var session: LiveSession?
    @State private var feedStatus = ""
    @State private var end = 0
    @State private var hovered: Int?
    @State private var playing = false
    @State private var range = 100
    @State private var average = "EMA 20"
    @State private var lineMode = false
    @AppStorage("favorites") private var favorites = "BTCUSDT,ETHUSDT,SOLUSDT,BNBUSDT,XRPUSDT,ADAUSDT"
    private var symbols: [String] { favorites.split(separator:",").map(String.init) }
    private var visible: [Candle] { Array(bars.prefix(end).suffix(range)) }
    private var selection: Candle? {
        let slice = visible
        if let i=hovered, slice.indices.contains(i) { return slice[i] }
        return slice.last
    }

    private func stopLive() {
        let current = session
        session = nil
        current?.stop()
        feedStatus = ""
    }
    @MainActor private func startLive() {
        guard !busy, session == nil, request.source == "Binance" else { return }
        playing = false
        end = bars.count
        hovered = nil
        errorText = ""
        do {
            let current = try LiveSession(request)
            session = current
            feedStatus = "Connecting…"
            DispatchQueue.global(qos: .userInitiated).async {
                var message = "Stream ended."
                do {
                    try current.readFrames { frame in
                        DispatchQueue.main.async {
                            guard session === current else { return }
                            feedStatus = frame.status ?? ""
                            if !frame.bars.isEmpty {
                                bars = frame.bars
                                end = bars.count
                            }
                        }
                    }
                } catch { message = error.localizedDescription }
                let failure = message
                DispatchQueue.main.async {
                    guard session === current else { return }
                    stopLive()
                    errorText = failure
                }
            }
        } catch { errorText = error.localizedDescription }
    }

    @MainActor private func load(_ next: Request) {
        guard !busy else { return }
        let resume = session != nil && next.source == "Binance"
        stopLive()
        request = next
        playing = false
        errorText = ""
        bars = []
        hovered = nil
        end = 0
        if resume { startLive(); return }
        busy = true
        Task {
            do {
                let rows = try await Task.detached { try Engine.read(next) }.value
                bars = rows
                end = rows.count
            } catch { errorText = error.localizedDescription }
            busy = false
        }
    }
    private func choose(_ s: String) {
        let name = s.trimmingCharacters(in:.whitespacesAndNewlines).uppercased()
        guard !name.isEmpty, name.utf8.count <= 32, name.range(of:"^[A-Z0-9./_-]+$",options:.regularExpression) != nil else {
            errorText = "Check the ticker and try again."
            return
        }
        ticker = ""
        load(Request(source:request.source,symbol:name,minutes:request.minutes))
    }
    private func step(_ n: Int) {
        if n < bars.count { stopLive() }
        end = min(bars.count,max(1,n))
        hovered = nil
        if end == bars.count { playing = false }
    }
    private var sidebar: some View {
        VStack(alignment:.leading,spacing:12) {
            Picker("Source",selection:Binding(get:{request.source},set:{ source in
                let sample = ["Kraken":"XBTUSD","Frankfurter":"EURUSD","Alpaca":"AAPL","TwelveData":"EUR/USD"][source] ?? "BTCUSDT"
                load(Request(source:source,symbol:sample,minutes:source=="Frankfurter" ? 1440 : 5))
            })) {
                ForEach(["Demo","Binance","Futures","Bybit","Kraken","Frankfurter","Alpaca","TwelveData"],id:\.self) { Text($0) }
            }.padding(.horizontal)
            if request.source == "Binance" {
                Toggle("Live prices", isOn: Binding(get: { session != nil }, set: { enabled in
                    if enabled { startLive() } else { stopLive() }
                }))
                .toggleStyle(.switch).padding(.horizontal)
                .help("Follow Binance spot candles. Rewinding stops live updates.")
            }
            TextField("Find a ticker",text:$ticker).textFieldStyle(.roundedBorder).padding(.horizontal).onSubmit { choose(ticker) }
            List(selection:Binding<String?>(get:{request.symbol},set:{ if let s=$0 { choose(s) } })) {
                Section("Watchlist") {
                    ForEach(symbols,id:\.self) { item in
                        Label(item,systemImage:"chart.xyaxis.line").tag(item)
                            .contextMenu {
                                Button("Remove from Watchlist") { favorites = symbols.filter{$0 != item}.joined(separator:",") }
                            }
                    }
                }
            }.listStyle(.sidebar)
            Button { favorites = (symbols+[request.symbol]).joined(separator:",") } label: {
                Label("Add to Watchlist",systemImage:"plus")
            }.disabled(symbols.contains(request.symbol) || symbols.count >= 100).padding()
        }.disabled(busy).padding(.top,12).navigationSplitViewColumnWidth(min:200,ideal:224,max:330)
    }
    private var controls: some View {
        HStack {
            Picker("Interval", selection:Binding(get:{request.minutes},set:{ load(Request(source:request.source,symbol:request.symbol,minutes:$0)) })) {
                ForEach([1,5,15,60,1440],id:\.self) { m in Text(m == 1440 ? "1D" : m == 60 ? "1h" : "\(m)m") }
            }.pickerStyle(.segmented).labelsHidden().frame(width:230).disabled(request.source=="Frankfurter")
            Spacer()
            Picker("Chart",selection:$lineMode) {
                Text("Candles").tag(false)
                Text("Line").tag(true)
            }.labelsHidden().frame(width:102)
            Picker("Overlay",selection:$average) {
                ForEach(["EMA 20","SMA 50","None"],id:\.self) { Text($0) }
            }.labelsHidden().frame(width:104)
            Picker("Range",selection:$range) {
                ForEach([50,100,200],id:\.self) { n in Text("\(n) bars") }
            }.labelsHidden().frame(width:102)
        }.disabled(busy)
    }
    private var replay: some View {
        HStack {
            Button { playing=false; step(end-1) } label: { Label("Previous",systemImage:"backward.end.fill") }.disabled(end<=1)
            Button {
                if end==bars.count { step(max(1,end*2/3)) }
                playing.toggle()
            } label: { Label(playing ? "Pause" : "Play",systemImage:playing ? "pause.fill" : "play.fill") }
            Button { playing=false; step(end+1) } label: { Label("Next",systemImage:"forward.end.fill") }.disabled(end==bars.count)
            Slider(value:Binding(get:{Double(end)},set:{playing=false;step(Int($0))}),in:1...Double(max(2,bars.count)),step:1).accessibilityLabel("Replay bar")
            Text("\(end) / \(bars.count)").monospacedDigit()
            Button("Latest") { step(bars.count) }
        }.labelStyle(.iconOnly).disabled(bars.count<2)
    }
    var body: some View {
        NavigationSplitView {
            sidebar
        } detail: {
            VStack(alignment:.leading,spacing:16) {
                controls
                if session != nil {
                    Label(feedStatus, systemImage: feedStatus == "Streaming" ? "wave.3.right" : "clock")
                        .foregroundStyle(.secondary).textSelection(.enabled)
                }
                if !errorText.isEmpty { Text(errorText).foregroundStyle(.red).textSelection(.enabled) }
                if busy {
                    ProgressView("Loading \(request.symbol)…").frame(maxWidth:.infinity,maxHeight:.infinity)
                } else if let b=selection {
                    HStack(alignment:.firstTextBaseline,spacing:12) {
                        Text(number(b.close)).font(.largeTitle.bold()).monospacedDigit()
                        Text(b.close >= b.open ? "▲ +"+number(b.close-b.open) : "▼ "+number(b.close-b.open)).foregroundStyle(b.close>=b.open ? Color.green : Color.red)
                        Spacer()
                        if session == nil {
                            Text(end < bars.count ? "Replay" : request.source=="Demo" ? "Simulated prices" : "Snapshot").foregroundStyle(.secondary)
                        }
                        Text(b.stamp+" UTC")
                    }
                    Text("O  \(number(b.open))     H  \(number(b.high))     L  \(number(b.low))     Vol  \(number(b.volume))     RSI 14  \(number(b.rsi))")
                        .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                    MarketPlot(bars:visible,average:average,lineMode:lineMode,hovered:$hovered)
                    Divider()
                    replay
                } else { Spacer() }
            }.padding(20).frame(minWidth:620,minHeight:440)
        }
        .navigationTitle(request.symbol)
        .navigationSubtitle(request.source)
        .toolbar {
            Button { load(request) } label: { Label("Refresh",systemImage:"arrow.clockwise") }.disabled(busy).keyboardShortcut("r")
            Button {
                do { try Engine.process().run() } catch { errorText=error.localizedDescription }
            } label: { Label("Full Workspace",systemImage:"rectangle.split.3x1") }
            .help("Open the saved workspace for Pine, layouts, order flow and paper trading")
            .keyboardShortcut("w",modifiers:[.command,.shift])
        }
        .onAppear { if bars.isEmpty { load(request) } }
        .onDisappear { stopLive() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.willTerminateNotification)) { _ in stopLive() }
        .onReceive(Timer.publish(every:0.4,on:.main,in:.common).autoconnect()) { _ in
            if playing { step(end+1) }
        }
    }
}

struct Terminal: App {
    var body: some Scene {
        WindowGroup { Markets() }.defaultSize(width:1180,height:760)
        .commands { SidebarCommands() }
    }
}

@main enum Entry {
    @MainActor static func main() throws {
        if CommandLine.arguments.contains("--smoke-test") {
            let bars = try Engine.read(Request())
            guard bars.count==600, bars[19].ema != nil, bars[49].sma != nil, bars[14].rsi != nil else { exit(2) }
            let demo = try LiveSession(Request())
            var sizes: [Int] = []
            var last: Candle?
            try demo.readFrames { frame in
                guard frame.status == "Simulated prices" else { exit(2) }
                sizes.append(frame.bars.count)
                last = frame.bars.last
            }
            guard sizes == [599,599,600,600,600,600,600], last?.ema == bars.last?.ema,
                  last?.close == bars.last?.close else { exit(2) }
            print("SwiftUI snapshot and stream verified")
        } else { Terminal.main() }
    }
}
