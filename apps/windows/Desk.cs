using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace Wickstride.Native;

record Trace(string Kind, string Label, double?[] Values)
{
    public static Brush BrushFor(int index) {
        if (SystemParameters.HighContrast) return SystemColors.WindowTextBrush;
        Brush[] palette = [Brushes.MediumOrchid, Brushes.DarkCyan, Brushes.DeepPink,
                           Brushes.DodgerBlue, Brushes.SlateBlue, Brushes.DarkOrange];
        return palette[index % palette.Length];
    }
}
record Report(int Version, string Summary, Trace[] Lines);
record Study(string Symbol, int Minutes, bool Closed, int Range, Candle[] Bars, string Script, Candle[][] Peers);

static partial class Engine
{
    static readonly JsonSerializerOptions Wire = new() { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };

    static async Task<T> Query<T>(string command, Study? input, CancellationToken token) where T : class
    {
        var start = new ProcessStartInfo(PathName) {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, StandardInputEncoding = new UTF8Encoding(false),
            RedirectStandardOutput = true, StandardOutputEncoding = Encoding.UTF8,
            RedirectStandardError = true, StandardErrorEncoding = Encoding.UTF8
        };
        start.ArgumentList.Add(command);
        using var child = Process.Start(start) ?? throw new IOException("Could not start the chart engine.");
        var output = child.StandardOutput.ReadToEndAsync();
        var error = child.StandardError.ReadToEndAsync();
        try {
            if (input != null)
                await JsonSerializer.SerializeAsync(child.StandardInput.BaseStream, input, Wire, token);
            child.StandardInput.Close();
            await child.WaitForExitAsync(token);
            if (child.ExitCode != 0) throw new IOException((await error).Trim());
            return JsonSerializer.Deserialize<T>(await output, Wire) ?? throw new InvalidDataException("Empty chart response.");
        } finally {
            try { if (!child.HasExited) child.Kill(); } catch (InvalidOperationException) { }
        }
    }
    public static Task<Dictionary<string,string>> Library() =>
        Query<Dictionary<string,string>>("--pine-library", null, CancellationToken.None);
    public static async Task<Report> Evaluate(Study input, CancellationToken token) {
        var result = await Query<Report>("--chart-study", input, token);
        if (result.Version != 1 || result.Lines.Any(l => l.Values.Length != Math.Min(input.Range, input.Bars.Length)))
            throw new InvalidDataException("Unexpected chart response.");
        return result;
    }
}

public partial class MainWindow
{
    int layout, peerVersion;
    bool compare;
    string[] names = [];
    Candle[][] peers = [];
    string script = "";
    CancellationTokenSource? evaluation;
    PriceChart[] charts = [];
    TextBlock[] headings = [];
    Trace[] lines = [];

    void InitializeDesk()
    {
        charts = [Plot, PeerOne, PeerTwo, PeerThree];
        headings = [PrimaryName, FirstName, SecondName, ThirdName];
        foreach (var chart in charts) chart.Crosshair = Crosshair;
        Closed += (_, _) => { peerVersion++; evaluation?.Cancel(); };
    }

    void LayoutClick(object sender, RoutedEventArgs e)
    {
        Pause();
        var dialog = new LayoutDialog(symbol, Provider, layout, compare) { Owner = this };
        if (names.Length > 0) dialog.Tickers.Text = string.Join(", ",names);
        if (dialog.ShowDialog() != true) return;
        layout = dialog.Mode.SelectedIndex;
        compare = dialog.Compare.IsChecked == true;
        names = dialog.Symbols;
        ReloadPeers();
    }
    void PineClick(object sender, RoutedEventArgs e)
    {
        Pause();
        var dialog = new PineDialog(script, Summary.Text) { Owner = this };
        if (dialog.ShowDialog() != true) return;
        script = dialog.Applied;
        if (bars.Length > 0) Seek(end);
    }

    async void ReloadPeers()
    {
        var id = ++peerVersion;
        peers = [];
        ClearReport();
        ArrangeTiles();
        PeerState.Text = "";
        if (names.Length == 0) { if (bars.Length > 0) Seek(end); return; }
        PeerState.Text = "Loading linked charts…";
        var source = Provider;
        int minutes = Minutes[Interval.SelectedIndex];
        try {
            var snapshots = new List<Candle[]>();
            foreach (var name in names) {
                var rows = await Engine.Read(source, name, minutes);
                if (id != peerVersion) return;
                snapshots.Add(source == "Demo" ? rows : rows[..^1]);
            }
            peers = snapshots.ToArray();
            PeerState.Text = source == "Demo" ? "Linked by UTC" : "Linked by UTC · Peer snapshots · Refresh to update";
        } catch (Exception ex) {
            if (id != peerVersion) return;
            PeerState.Text = "Linked charts · " + ex.Message;
        }
        ArrangeTiles();
        if (bars.Length > 0) Seek(end);
    }

    void ArrangeTiles()
    {
        int count = peers.Length == 0 || layout == 0 ? 1 : layout == 3 ? 4 : 2;
        Panels.Columns = count == 4 || (count == 2 && layout == 1) ? 2 : 1;
        Panels.Rows = count / Panels.Columns;
        for (int i = 0; i < 4; i++) {
            ((FrameworkElement)Panels.Children[i]).Visibility = i < count ? Visibility.Visible : Visibility.Collapsed;
            headings[i].Visibility = count > 1 ? Visibility.Visible : Visibility.Collapsed;
            headings[i].Text = "";
            if (i > 0) charts[i].Set([], 0, false);
        }
        LayoutButton.Content = "Layout · " + new[] { "Single", "Columns", "Rows", "Grid" }[layout] + (compare ? " + Compare" : "") + " …";
    }

    void Crosshair(int index)
    {
        for (int i = 0; i < charts.Length; i++) {
            var current = charts[i].Highlight(index);
            if (i == 0 && current != null) ShowBar(current);
            if (i <= peers.Length)
                headings[i].Text = (i == 0 ? symbol : names[i-1]) + "    " + Candle.Format(current?.Close);
        }
        int j = index < 0 ? Plot.Count - 1 : index;
        for (int i = 0; i < lines.Length; i++) {
            var trace = lines[i];
            var title = trace.Kind == "peer" ? names[i] + "  " + trace.Label :
                trace.Label + "  " + Candle.Format(j >= 0 && j < trace.Values.Length ? trace.Values[j] : null);
            ((TextBlock)Legend.Children[i]).Text = title;
        }
    }

    void ClearReport()
    {
        evaluation?.Cancel();
        lines = [];
        Legend.Children.Clear();
        Summary.Text = "";
        Plot.Apply([]);
    }

    void RenderWindow(Candle[] primary)
    {
        ClearReport();
        for (int i = 0; i < Panels.Rows * Panels.Columns; i++) {
            var data = i == 0 ? null : peers[i-1].ToDictionary(b => b.Time);
            charts[i].Set(primary, Overlay.SelectedIndex, StyleBox.SelectedIndex == 1, data);
        }
        Crosshair(HoverIndex());
        Analyze();
    }

    int HoverIndex() => charts.FirstOrDefault(chart => chart.IsMouseOver)?.MouseIndex() ?? -1;

    async void Analyze()
    {
        if (script.Length == 0 && (!compare || peers.Length == 0)) return;
        using var current = new CancellationTokenSource();
        evaluation = current;
        try {
            await Task.Delay(70, current.Token);
            var input = new Study(symbol, Minutes[Interval.SelectedIndex], Provider == "Demo" || end < bars.Length,
                                  Plot.Count, bars[..end], script, compare ? peers : []);
            var result = await Engine.Evaluate(input, current.Token);
            if (current.IsCancellationRequested) return;
            Summary.Text = result.Summary;
            Summary.ToolTip = result.Summary;
            lines = result.Lines;
            for (int i = 0; i < lines.Length; i++) {
                var label = new TextBlock { Margin = new Thickness(0,0,16,0), FontWeight = FontWeights.SemiBold };
                label.Foreground = Trace.BrushFor(i);
                Legend.Children.Add(label);
            }
            Plot.Apply(lines);
            Crosshair(HoverIndex());
        } catch (Exception ex) {
            if (!current.IsCancellationRequested) Summary.Text = ex.Message;
        } finally {
            if (evaluation == current) evaluation = null;
        }
    }
}
