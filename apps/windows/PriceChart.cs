using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;

namespace Wickstride.Native;

public sealed class PriceChart : FrameworkElement
{
    Candle[] axis = [];
    Candle?[] bars = [];
    Trace[] lines = [];
    int overlay, hover = -1;
    bool line;
    public Action<int>? Crosshair { get; set; }
    public int Count => axis.Length;

    public void Set(Candle[] data, int study, bool asLine, Dictionary<long,Candle>? peer = null)
    {
        axis = data;
        bars = peer == null ? data : data.Select(b => peer.GetValueOrDefault(b.Time)).ToArray();
        lines = [];
        overlay = study;
        line = asLine;
        hover = -1;
        InvalidateVisual();
    }
    internal void Apply(Trace[] traces) { lines = traces; InvalidateVisual(); }

    internal Candle? Highlight(int index)
    {
        hover = index >= 0 && index < Count ? index : -1;
        InvalidateVisual();
        return Count == 0 ? null : bars[hover < 0 ? Count - 1 : hover];
    }
    internal int MouseIndex() => Count == 0 ? -1 :
        Math.Clamp((int)(Mouse.GetPosition(this).X * Count / Math.Max(1, ActualWidth - 106)),0,Count-1);

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        Crosshair?.Invoke(MouseIndex());
    }
    protected override void OnMouseLeave(MouseEventArgs e)
    {
        base.OnMouseLeave(e);
        Crosshair?.Invoke(-1);
    }
    protected override void OnRender(DrawingContext dc)
    {
        base.OnRender(dc);
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(RenderSize));
        if (Count == 0 || ActualWidth < 180 || ActualHeight < 80) return;
        double w = ActualWidth - 106, h = ActualHeight - 44, dx = w / Count;
        var text = System.Windows.Documents.TextElement.GetForeground(this);
        bool dark = text is SolidColorBrush brush && brush.Color.G > 150;
        Brush up = dark ? Brushes.Turquoise : Brushes.Teal;
        Brush down = dark ? Brushes.LightCoral : Brushes.Crimson;
        if (SystemParameters.HighContrast) { up = SystemColors.WindowTextBrush; down = SystemColors.HighlightBrush; }
        var accent = new Pen(dark ? Brushes.LightSkyBlue : Brushes.RoyalBlue, 2);
        var study = new Pen(dark ? Brushes.Gold : Brushes.DarkOrange, 1.7);
        var grid = new Pen(dark ? Brushes.DimGray : Brushes.LightGray, 0.7);
        void Label(string s, double x, double y, bool right = true)
        {
            var t = new FormattedText(s, CultureInfo.CurrentCulture, FlowDirection.LeftToRight,
                new Typeface("Segoe UI"), 12, text, VisualTreeHelper.GetDpi(this).PixelsPerDip);
            dc.DrawText(t, new Point(x - (right ? t.Width : 0), y - t.Height / 2));
        }
        var present = bars.OfType<Candle>().ToArray();
        if (present.Length == 0) { Label("No matching bars",10,h/2,false); return; }
        double? Average(Candle b) => overlay == 0 ? b.Ema : overlay == 1 ? b.Sma : null;
        double lo = present.Min(b => Math.Min(b.Low, Average(b) ?? b.Low));
        double hi = present.Max(b => Math.Max(b.High, Average(b) ?? b.High));
        double bottom = double.PositiveInfinity, top = double.NegativeInfinity;
        foreach (var trace in lines)
            foreach (double? opt in trace.Values)
                if (opt is double v) {
                    if (trace.Kind == "panel") { bottom = Math.Min(bottom,v); top = Math.Max(top,v); }
                    else { lo = Math.Min(lo,v); hi = Math.Max(hi,v); }
                }
        bool panel = bottom <= top;
        double priceHeight = h * (panel ? 0.56 : 0.8);
        double pad = Math.Max((hi - lo) * 0.06, Math.Max(1e-6, Math.Abs(lo)*0.00001));
        double volume = Math.Max(1, present.Max(b => b.Volume));
        double X(int i) => (i + 0.5)*dx;
        double Y(double v) => 10 + priceHeight * (hi + pad - v) / (hi - lo + 2 * pad);
        int ticks = h < 200 ? 2 : 4;
        for (int i=0; i<=ticks; i++) {
            double v = lo - pad + (hi-lo+2*pad)*i/ticks;
            dc.DrawLine(grid, new Point(0,Y(v)), new Point(w,Y(v)));
            Label(Candle.Format(v), ActualWidth - 2, Y(v));
        }
        for (int i=0; i<Count; i++) {
            if (bars[i] is not Candle b) continue;
            Candle? previous = i > 0 ? bars[i-1] : null;
            bool rising = b.Close >= b.Open;
            var color = rising ? up : down;
            var pen = new Pen(color, 1);
            var width = Math.Max(1, dx * 0.66);
            if (line) {
                if (previous != null) dc.DrawLine(accent, new Point(X(i-1),Y(previous.Close)),new Point(X(i),Y(b.Close)));
                else dc.DrawEllipse(accent.Brush, null, new Point(X(i),Y(b.Close)),2,2);
            } else {
                dc.DrawLine(pen,new Point(X(i),Y(b.High)),new Point(X(i),Y(b.Low)));
                dc.DrawRectangle(rising && dx>4 ? null : color,pen,
                    new Rect(X(i)-width/2,Math.Min(Y(b.Open),Y(b.Close)),width,Math.Max(1, Math.Abs(Y(b.Open)-Y(b.Close)))));
            }
            if (previous != null && Average(previous) is double a && Average(b) is double v)
                dc.DrawLine(study,new Point(X(i-1),Y(a)),new Point(X(i),Y(v)));
            double vh = (panel ? 0.09 : 0.15) * h * b.Volume/volume;
            dc.PushOpacity(0.45);
            dc.DrawRectangle(color,null,new Rect(X(i)-width/2,h*(panel ? 0.68 : 1)+12-vh,width,vh));
            dc.Pop();
        }
        if (panel) {
            dc.DrawLine(grid,new Point(0,12+h*0.72),new Point(w,12+h*0.72));
            Label(Candle.Format(top),ActualWidth-2,12+h*0.76);
            if (h>175) Label(Candle.Format(bottom),ActualWidth-2,h+10);
        }
        for (int j=0; j<lines.Length; j++) {
            var trace = lines[j];
            var pen = new Pen(Trace.BrushFor(j),1.7);
            if (trace.Kind=="peer") pen.DashStyle = DashStyles.Dash;
            Point? prev = null;
            for (int i=0; i<Count; i++) {
                if (trace.Values[i] is not double v) { prev=null; continue; }
                double y = trace.Kind=="panel" ? 12+h*(0.76+0.23*(top==bottom ? 0.5 : (top-v)/(top-bottom))) : Y(v);
                var point = new Point(X(i),y);
                if (prev is Point p) dc.DrawLine(pen,p,point);
                else dc.DrawEllipse(pen.Brush,null,point,1.5,1.5);
                prev = point;
            }
        }
        if (hover >= 0) {
            dc.DrawLine(new Pen(text,1),new Point(X(hover),10),new Point(X(hover),h+12));
            if (bars[hover] is Candle selected) dc.DrawEllipse(text,null,new Point(X(hover),Y(selected.Close)),4,4);
        }
        if (w>215) Label(axis[0].Stamp,0,ActualHeight-12,false);
        Label(axis[^1].Stamp+" UTC",w,ActualHeight-12);
    }
}
