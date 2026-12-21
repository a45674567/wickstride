using System;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;

namespace Wickstride.Native;

public partial class MainWindow : Window
{
    static readonly int[] Minutes = [1, 5, 15, 60, 1440];
    static readonly int[] Ranges = [50, 100, 200];
    static readonly string FavoritesPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Wickstride", "native-watchlist.txt");
    readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(400) };
    readonly ObservableCollection<string> favorites = [];
    string symbol = "BTCUSDT";
    string Provider => (string)SourceBox.SelectedItem;
    Candle[] bars = [];
    bool ready, loading, setting;
    int end;

    public MainWindow()
    {
        InitializeComponent();
        SourceBox.ItemsSource = new[] { "Demo", "Binance", "Futures", "Kraken", "Bybit", "Frankfurter", "Alpaca", "TwelveData" };
        Interval.ItemsSource = new[] { "1 min", "5 min", "15 min", "1 hour", "1 day" };
        Overlay.ItemsSource = new[] { "EMA 20", "SMA 50", "None" };
        StyleBox.ItemsSource = new[] { "Candles", "Line" };
        RangeBox.ItemsSource = Ranges.Select(n => $"{n} bars").ToArray();
        SourceBox.SelectedIndex = Overlay.SelectedIndex = StyleBox.SelectedIndex = 0;
        RangeBox.SelectedIndex = Interval.SelectedIndex = 1;
        string[] initial = ["BTCUSDT", "ETHUSDT", "SOLUSDT", "BNBUSDT", "XRPUSDT", "ADAUSDT"];
        try {
            if (File.Exists(FavoritesPath)) initial = File.ReadLines(FavoritesPath).Where(Valid).Distinct().Take(100).ToArray();
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
        foreach (var item in initial) favorites.Add(item);
        Watch.ItemsSource = favorites;
        Plot.Inspect = ShowBar;
        timer.Tick += (_, _) => Seek(end + 1);
        Closed += (_, _) => timer.Stop();
        Loaded += (_, _) => { ready = true; LoadMarket(); };
    }

    static bool Valid(string s) => Regex.IsMatch(s, @"^[A-Z0-9./_-]{1,32}$");
    void Save()
    {
        try {
            Directory.CreateDirectory(Path.GetDirectoryName(FavoritesPath)!);
            File.WriteAllLines(FavoritesPath, favorites);
        } catch (Exception ex) { Message.Text = ex.Message; }
    }
    void AddFavorite(object sender, RoutedEventArgs e)
    {
        if (!favorites.Contains(symbol) && favorites.Count < 100) {
            favorites.Add(symbol);
            Watch.SelectedItem = symbol;
            Save();
        }
    }
    void RemoveFavorite(object sender, RoutedEventArgs e)
    {
        if (Watch.SelectedItem is string name) { favorites.Remove(name); Save(); }
    }
    void ProviderChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!ready || loading) return;
        symbol = Provider switch {
            "Frankfurter" => "EURUSD", "Kraken" => "XBTUSD", "Alpaca" => "AAPL",
            "TwelveData" => "EUR/USD", _ => "BTCUSDT"
        };
        setting = true;
        Interval.SelectedIndex = Provider == "Frankfurter" ? 4 : 1;
        setting = false;
        LoadMarket();
    }
    void PickFavorite(object sender, SelectionChangedEventArgs e)
    {
        if (!ready || loading || Watch.SelectedItem is not string item || item == symbol) return;
        symbol = item;
        LoadMarket();
    }
    void Choose(object sender, RoutedEventArgs e)
    {
        if (loading) return;
        var input = Ticker.Text.Trim().ToUpperInvariant();
        if (!Valid(input)) { Message.Text = "Check the ticker and try again."; return; }
        symbol = input;
        LoadMarket();
    }
    void TickerKey(object sender, KeyEventArgs e) { if (e.Key == Key.Enter) Choose(sender, e); }
    void Shortcut(object sender, KeyEventArgs e)
    {
        if (Keyboard.Modifiers != ModifierKeys.Control) return;
        if (e.Key == Key.R) { LoadMarket(); e.Handled = true; }
        if (e.Key == Key.K) { Ticker.Focus(); Ticker.SelectAll(); e.Handled = true; }
    }
    void IntervalChanged(object sender, SelectionChangedEventArgs e) { if (ready && !setting) LoadMarket(); }
    void ViewChanged(object sender, SelectionChangedEventArgs e) { if (ready && bars.Length > 0) Seek(end); }
    void RefreshClick(object sender, RoutedEventArgs e) => LoadMarket();
    void Workspace(object sender, RoutedEventArgs e)
    {
        try { Process.Start(new ProcessStartInfo(Engine.PathName) { UseShellExecute = false }); }
        catch (Exception ex) { Message.Text = ex.Message; }
    }

    async void LoadMarket()
    {
        if (loading) return;
        loading = true;
        Pause();
        Watch.SelectedItem = symbol;
        Ticker.Text = symbol;
        Market.Text = $"{symbol}    ·    {Provider}";
        Title = $"{symbol} — Wickstride";
        Replay.IsEnabled = Refresh.IsEnabled = SourceBox.IsEnabled = Interval.IsEnabled = Watch.IsEnabled = Ticker.IsEnabled = false;
        bars = [];
        Plot.Set(bars, 0, false);
        Price.Text = Delta.Text = TimeLabel.Text = Stats.Text = "";
        Message.Text = "Loading chart…";
        try {
            bars = await Engine.Read(Provider, symbol, Minutes[Interval.SelectedIndex]);
            CursorBar.Maximum = Math.Max(2, bars.Length);
            Seek(bars.Length);
            Replay.IsEnabled = bars.Length > 1;
        } catch (Exception ex) { Message.Text = "Could not load chart. " + ex.Message; }
        finally {
            Refresh.IsEnabled = SourceBox.IsEnabled = Watch.IsEnabled = Ticker.IsEnabled = true;
            Interval.IsEnabled = Provider != "Frankfurter";
            loading = false;
        }
    }
    void Pause() { timer.Stop(); Play.Content = "Play"; }
    void Toggle(object sender, RoutedEventArgs e)
    {
        if (timer.IsEnabled) { Pause(); return; }
        if (end == bars.Length) Seek(Math.Max(1, end * 2 / 3));
        timer.Start();
        Play.Content = "Pause";
    }
    void StepBack(object sender, RoutedEventArgs e) { Pause(); Seek(end - 1); }
    void StepForward(object sender, RoutedEventArgs e) { Pause(); Seek(end + 1); }
    void Latest(object sender, RoutedEventArgs e) => Seek(bars.Length);
    void Slide(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (!setting && !loading && bars.Length > 0) { Pause(); Seek((int)e.NewValue); }
    }
    void Seek(int index)
    {
        end = Math.Clamp(index, 1, bars.Length);
        if (end == bars.Length) Pause();
        setting = true;
        CursorBar.Value = end;
        setting = false;
        Prev.IsEnabled = end > 1;
        Next.IsEnabled = end < bars.Length;
        Message.Text = end < bars.Length ? "Replay" : Provider == "Demo" ? "Simulated prices" : "Snapshot   ·   Refresh to update";
        Position.Text = $"{end} / {bars.Length}";
        var start = Math.Max(0, end - Ranges[RangeBox.SelectedIndex]);
        Plot.Set(bars[start..end], Overlay.SelectedIndex, StyleBox.SelectedIndex == 1);
        ShowBar(bars[end - 1]);
    }
    void ShowBar(Candle b)
    {
        Price.Text = Candle.Format(b.Close);
        Delta.Text = (b.Close >= b.Open ? "▲ +" : "▼ ") + Candle.Format(b.Close - b.Open);
        TimeLabel.Text = b.Stamp + " UTC";
        Stats.Text = $"O {Candle.Format(b.Open)}    H {Candle.Format(b.High)}    L {Candle.Format(b.Low)}    Vol {Candle.Format(b.Volume)}    RSI 14 {Candle.Format(b.Rsi)}";
    }
    internal void SmokeTest(Candle[] data)
    {
        bars = data;
        CursorBar.Maximum = bars.Length;
        Seek(200);
        if (Price.Text != Candle.Format(data[199].Close) || Plot.Count != 100) throw new InvalidDataException("Replay mismatch");
        Plot.Measure(new Size(800, 500));
        Plot.Arrange(new Rect(0, 0, 800, 500));
        var image = new System.Windows.Media.Imaging.RenderTargetBitmap(800, 500, 96, 96, PixelFormats.Pbgra32);
        image.Render(Plot);
        var pixels = new byte[800*500*4];
        image.CopyPixels(pixels, 3200, 0);
        if (!pixels.Any(x => x != 0)) throw new InvalidDataException("Empty plot");
    }
}
