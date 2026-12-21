using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Input;

namespace Wickstride.Native;

static class Draft
{
    static readonly string Root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Wickstride");
    public static string Read(string file, string fallback) {
        try { return File.ReadAllText(Path.Combine(Root,file)); }
        catch (IOException) { return fallback; }
        catch (UnauthorizedAccessException) { return fallback; }
    }
    public static void Save(Window owner, string file, string content) {
        try {
            Directory.CreateDirectory(Root);
            File.WriteAllText(Path.Combine(Root,file),content);
        } catch (Exception ex) { MessageBox.Show(owner,ex.Message,"Could not save draft"); }
    }
}

public partial class LayoutDialog : Window
{
    readonly string primary;
    public string[] Symbols { get; private set; } = [];
    public LayoutDialog(string symbol, string provider, int layout, bool compare)
    {
        InitializeComponent();
        primary = symbol;
        Mode.ItemsSource = new[] {"Single","Columns","Rows","Grid"};
        Mode.SelectedIndex = layout;
        Compare.Content = "Compare returns on " + symbol;
        Compare.IsChecked = compare;
        Tickers.Text = Draft.Read("linked-tickers.txt","ETHUSDT, SOLUSDT, BNBUSDT");
        Notice.Text = $"Each peer requests a {provider} snapshot. Provider fees may apply.";
    }
    void Apply(object sender, RoutedEventArgs e) {
        int count = Mode.SelectedIndex switch { 0 => 0, 3 => 3, _ => 1 };
        var names = Tickers.Text.ToUpperInvariant().Split(',',StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
        Symbols = Compare.IsChecked == true ? names : names.Take(count).ToArray();
        if (Symbols.Length < count || Symbols.Length > 3 || (Symbols.Length == 0 && Compare.IsChecked == true) ||
            Symbols.Distinct().Count() != Symbols.Length || Symbols.Contains(primary) ||
            !Symbols.All(s => Regex.IsMatch(s,@"^[A-Z0-9./_-]{1,32}$"))) {
            Problem.Text = "Enter distinct tickers, excluding " + primary + ".";
            return;
        }
        if (Symbols.Length > 0) Draft.Save(this,"linked-tickers.txt",Tickers.Text);
        DialogResult = true;
    }
}

public partial class PineDialog : Window
{
    Dictionary<string,string> library = [];
    public string Applied { get; private set; } = "";
    public PineDialog(string script, string summary)
    {
        InitializeComponent();
        Editor.Text = Draft.Read("native-draft.pine","//@version=6\nindicator(\"Fast EMA\", overlay=true)\nplot(ta.ema(close, 9))");
        RemoveButton.IsEnabled = script.Length > 0;
        Info.Text = summary;
        Info.ToolTip = summary;
        Closing += (_,_) => Draft.Save(this,"native-draft.pine",Editor.Text);
        Loaded += async (_,_) => {
            try {
                library = await Engine.Library();
                Examples.ItemsSource = library.Keys.Order().ToList();
                Examples.SelectedIndex = 0;
            } catch (Exception ex) { Info.Text = ex.Message; }
        };
    }
    void Example(object sender, RoutedEventArgs e) {
        if (Examples.SelectedItem is string name && MessageBox.Show(this,"Replace the saved draft with " + name + "?",
            "Load example",MessageBoxButton.OKCancel) == MessageBoxResult.OK) Editor.Text = library[name];
    }
    void Remove(object sender, RoutedEventArgs e) => DialogResult = true;
    void Run(object sender, RoutedEventArgs e) {
        if (string.IsNullOrWhiteSpace(Editor.Text) || Encoding.UTF8.GetByteCount(Editor.Text)>128000) {
            Info.Text = "Enter a script up to 128,000 bytes."; return;
        }
        Applied = Editor.Text;
        DialogResult = true;
    }
    void Shortcut(object sender, KeyEventArgs e) {
        if (e.Key == Key.Enter && Keyboard.Modifiers == ModifierKeys.Control) { e.Handled = true; Run(sender,e); }
    }
}
