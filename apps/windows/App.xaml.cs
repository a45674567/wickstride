using System;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows;

namespace Wickstride.Native;

public record Candle(long Time, double Open, double High, double Low, double Close,
                     double Volume, double? Ema, double? Sma, double? Rsi)
{
    public string Stamp => DateTimeOffset.FromUnixTimeMilliseconds(Time).ToString("dd MMM HH:mm");
    public static string Format(double? value) => value is double n
        ? n.ToString(Math.Abs(n) < 10 ? "N5" : "N2") : "—";
}

record Snapshot(int Version, string Symbol, string Source, int Minutes, Candle[] Bars);

static class Engine
{
    public static string PathName => Path.Combine(AppContext.BaseDirectory, "wickstride.exe");
    public static async Task<Candle[]> Read(string source, string symbol, int minutes)
    {
        var start = new ProcessStartInfo(PathName) {
            UseShellExecute = false, RedirectStandardOutput = true,
            RedirectStandardError = true, CreateNoWindow = true
        };
        foreach (string arg in new[] { "--chart-data", "--", source, symbol, minutes.ToString() })
            start.ArgumentList.Add(arg);
        using var p = Process.Start(start) ?? throw new IOException("Could not start the chart engine.");
        var output = p.StandardOutput.ReadToEndAsync();
        var error = p.StandardError.ReadToEndAsync();
        await p.WaitForExitAsync();
        if (p.ExitCode != 0) throw new IOException((await error).Trim());
        var result = JsonSerializer.Deserialize<Snapshot>(await output, new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
        if (result?.Version != 1 || result.Source != source || result.Symbol != symbol ||
            result.Minutes != minutes || result.Bars is not { Length: > 0 })
            throw new InvalidDataException("Unexpected chart response.");
        return result.Bars;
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
            window.SmokeTest(bars);
            Shutdown(0);
        } catch (Exception ex) {
            Console.Error.WriteLine(ex);
            Shutdown(2);
        }
    }
}
