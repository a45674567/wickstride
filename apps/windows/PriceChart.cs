using System;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;

namespace Wickstride.Native;

public sealed class PriceChart : FrameworkElement
{
    Candle[] bars = [];
    int overlay, hover = -1;
    bool line;
    public Action<Candle>? Inspect { get; set; }
    public int Count => bars.Length;
    public void Set(Candle[] data, int study, bool asLine, bool following = false)
    {
        bars = data;
        overlay = study;
        line = asLine;
        if (following && IsMouseOver && Count > 0)
            InspectAt(Mouse.GetPosition(this).X);
        else hover = -1;
        InvalidateVisual();
    }
    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (Count > 0) InspectAt(e.GetPosition(this).X);
        InvalidateVisual();
    }
    void InspectAt(double x)
    {
        int i = (int)(x * Count / Math.Max(1, ActualWidth - 106));
        hover = Math.Clamp(i, 0, Count - 1);
        Inspect?.Invoke(bars[hover]);
    }
    protected override void OnMouseLeave(MouseEventArgs e)
    {
        base.OnMouseLeave(e);
        hover = -1;
        if (Count > 0) Inspect?.Invoke(bars[^1]);
        InvalidateVisual();
    }
    protected override void OnRender(DrawingContext dc)
    {
        base.OnRender(dc);
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(RenderSize));
        if (Count == 0 || ActualWidth < 180 || ActualHeight < 110) return;
        double w = ActualWidth - 106, h = ActualHeight - 44, dx = w / Count;
        var text = System.Windows.Documents.TextElement.GetForeground(this);
        bool dark = text is SolidColorBrush brush && brush.Color.G > 150;
        Brush up = dark ? Brushes.Turquoise : Brushes.Teal;
        Brush down = dark ? Brushes.LightCoral : Brushes.Crimson;
        if (SystemParameters.HighContrast) { up = SystemColors.WindowTextBrush; down = SystemColors.HighlightBrush; }
        var accent = new Pen(dark ? Brushes.LightSkyBlue : Brushes.RoyalBlue, 2);
        var study = new Pen(dark ? Brushes.Gold : Brushes.DarkOrange, 1.7);
        var grid = new Pen(dark ? Brushes.DimGray : Brushes.LightGray, 0.7);
        double? Average(Candle b) => overlay == 0 ? b.Ema : overlay == 1 ? b.Sma : null;
        double lo = bars.Min(b => Math.Min(b.Low, Average(b) ?? b.Low));
        double hi = bars.Max(b => Math.Max(b.High, Average(b) ?? b.High));
        double pad = Math.Max((hi - lo) * 0.06, Math.Max(1e-6, Math.Abs(lo)*0.00001));
        double volume = Math.Max(1, bars.Max(b => b.Volume));
        double X(int i) => (i + 0.5)*dx;
        double Y(double v) => 10 + h * 0.8 * (hi + pad - v) / (hi - lo + 2 * pad);
        void Label(string s, double x, double y, bool right = true)
        {
            var t = new FormattedText(s, CultureInfo.CurrentCulture, FlowDirection.LeftToRight,
                new Typeface("Segoe UI"), 12, text, VisualTreeHelper.GetDpi(this).PixelsPerDip);
            dc.DrawText(t, new Point(x - (right ? t.Width : 0), y - t.Height / 2));
        }
        for (int i=0; i<=4; i++) {
            double v = lo - pad + (hi-lo+2*pad)*i/4;
            dc.DrawLine(grid, new Point(0,Y(v)), new Point(w,Y(v)));
            Label(Candle.Format(v), ActualWidth - 2, Y(v));
        }
        for (int i=0; i<Count; i++) {
            var b = bars[i];
            bool rising = b.Close >= b.Open;
            var color = rising ? up : down;
            var pen = new Pen(color, 1);
            var width = Math.Max(1, dx * 0.66);
            if (line) {
                if (i>0) dc.DrawLine(accent, new Point(X(i-1),Y(bars[i-1].Close)),new Point(X(i),Y(b.Close)));
                else dc.DrawEllipse(accent.Brush, null, new Point(X(i),Y(b.Close)),2,2);
            } else {
                dc.DrawLine(pen,new Point(X(i),Y(b.High)),new Point(X(i),Y(b.Low)));
                dc.DrawRectangle(rising && dx>4 ? null : color,pen,
                    new Rect(X(i)-width/2,Math.Min(Y(b.Open),Y(b.Close)),width,Math.Max(1, Math.Abs(Y(b.Open)-Y(b.Close)))));
            }
            if (i>0 && Average(bars[i-1]) is double a && Average(b) is double v)
                dc.DrawLine(study,new Point(X(i-1),Y(a)),new Point(X(i),Y(v)));
            double vh = 0.15 * h * b.Volume/volume;
            dc.PushOpacity(0.45);
            dc.DrawRectangle(color,null,new Rect(X(i)-width/2,h+12-vh,width,vh));
            dc.Pop();
        }
        if (hover >= 0) {
            dc.DrawLine(new Pen(text,1),new Point(X(hover),10),new Point(X(hover),h+12));
            dc.DrawEllipse(text,null,new Point(X(hover),Y(bars[hover].Close)),4,4);
        }
        Label(bars[0].Stamp,0,ActualHeight-12,false);
        Label(bars[^1].Stamp+" UTC",w,ActualHeight-12);
    }
}
