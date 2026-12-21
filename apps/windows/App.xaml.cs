using System;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Text;
using System.Windows;

namespace Wickstride.Native;

public record Candle(long Time, double Open, double High, double Low, double Close,
                     double Volume, double? Ema, double? Sma, double? Rsi)
{
    [System.Text.Json.Serialization.JsonIgnore]
    public string Stamp => DateTimeOffset.FromUnixTimeMilliseconds(Time).ToString("dd MMM HH:mm");
    public static string Format(double? value) => value is double n
        ? n.ToString(Math.Abs(n) < 10 ? "N5" : "N2") : "—";
}

record Snapshot(int Version, string Symbol, string Source, int Minutes, Candle[] Bars, string? Status);

static partial class Engine
{
    public static string PathName => Path.Combine(AppContext.BaseDirectory, "wickstride.exe");
    static readonly JsonSerializerOptions Json = new() { PropertyNameCaseInsensitive = true };
    static Process Start(string command, string source, string symbol, int minutes)
    {
        var start = new ProcessStartInfo(PathName) {
            UseShellExecute = false, RedirectStandardOutput = true, StandardOutputEncoding = Encoding.UTF8,
            RedirectStandardError = true, StandardErrorEncoding = Encoding.UTF8, CreateNoWindow = true
        };
        foreach (string arg in new[] { command, "--", source, symbol, minutes.ToString() })
            start.ArgumentList.Add(arg);
        return Process.Start(start) ?? throw new IOException("Could not start the chart engine.");
    }
    static Snapshot Decode(string text, string source, string symbol, int minutes, bool stream)
    {
        var result = JsonSerializer.Deserialize<Snapshot>(text, Json);
        if (result?.Version != 1 || result.Source != source || result.Symbol != symbol ||
            result.Minutes != minutes || result.Bars == null ||
            (stream ? string.IsNullOrEmpty(result.Status) : result.Bars.Length == 0))
            throw new InvalidDataException("Unexpected chart response.");
        return result;
    }
    public static async Task<Candle[]> Read(string source, string symbol, int minutes)
    {
        using var p = Start("--chart-data", source, symbol, minutes);
        var output = p.StandardOutput.ReadToEndAsync();
        var error = p.StandardError.ReadToEndAsync();
        await p.WaitForExitAsync();
        if (p.ExitCode != 0) throw new IOException((await error).Trim());
        return Decode(await output, source, symbol, minutes, false).Bars;
    }

    public static async Task Follow(string source, string symbol, int minutes,
                                    CancellationToken token, Action<Snapshot> update)
    {
        using var p = Start("--chart-stream", source, symbol, minutes);
        void Stop() {
            try { if (!p.HasExited) p.Kill(); }
            catch (InvalidOperationException) { } // Exited between the check and Kill.
        }
        // Close the child even if the window dispatcher is already shutting down.
        using var registration = token.Register(Stop);
        var error = p.StandardError.ReadToEndAsync();
        try {
            while (await p.StandardOutput.ReadLineAsync(token) is string line) {
                token.ThrowIfCancellationRequested();
                update(Decode(line, source, symbol, minutes, true));
            }
            await p.WaitForExitAsync(token);
            if (p.ExitCode != 0) throw new IOException((await error).Trim());
        } finally { Stop(); }
    }
}

public partial class App : Application
{
    protected override async void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        if (Array.IndexOf(e.Args, "--smoke-test") < 0) {
            MainWindow = new MainWindow();
            MainWindow.Show();
            return;
        }
        try {
            var bars = await Engine.Read("Demo", "BTCUSDT", 5);
            if (bars.Length != 600 || bars[19].Ema == null || bars[49].Sma == null || bars[14].Rsi == null)
                throw new InvalidDataException("Missing chart data.");
            var window = new MainWindow();
            await window.SmokeTest(bars);
            Shutdown(0);
        } catch (Exception ex) {
            Console.Error.WriteLine(ex);
            Shutdown(2);
        }
    }
}
