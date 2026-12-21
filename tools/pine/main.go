// One request per process. No broker, market client or external script imports.
package main

import (
	"candle/lang"
	"candle/market"
	"candle/pine"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"runtime/debug"
	"strconv"
	"time"
)

type request struct {
	Source, Symbol string
	Bars           []market.Bar
	Minutes        int64
	Tick           float64
	Closed         bool
}
type point struct {
	X    int
	Y    float64
	Text string
}
type segment struct {
	A, B int
	Y, Z float64
	Box  bool
}
type plot struct {
	Values []*float64
	Offset int
	Color  uint32
}
type result struct {
	Overlay  bool
	Plots    []plot
	Segments []segment
	Labels   []point
	Levels   []float64
	Alerts   []int
	Warnings []string
	Trades   []pine.StrategyTrade
	Curve    []float64
}

func check(err error) {
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
func finite(x float64) bool { return !math.IsNaN(x) && !math.IsInf(x, 0) }
func main() {
	debug.SetMemoryLimit(256 << 20)
	debug.SetMaxStack(8 << 20)
	time.AfterFunc(6*time.Second, func() { check(fmt.Errorf("script time limit exceeded")) })
	lang.Set("en")
	var req request
	check(json.NewDecoder(os.Stdin).Decode(&req))
	s, err := pine.Compile(req.Source)
	check(err)
	period := strconv.FormatInt(req.Minutes, 10)
	if req.Minutes == 1440 {
		period = "D"
	}
	m := s.Run(nil, req.Bars, nil, 0, pine.Env{Ticker: req.Symbol, Tick: req.Tick, IntervalMs: req.Minutes * 60000, Period: period, LastClosed: req.Closed, Loc: time.UTC, DayOf: func(t int64) int64 { return t / 86400000 }})
	check(m.Err)
	out := result{Overlay: s.Overlay, Plots: []plot{}, Segments: []segment{}, Labels: []point{}, Levels: []float64{}, Warnings: []string{}, Alerts: []int{}, Trades: []pine.StrategyTrade{}, Curve: []float64{}}
	for _, w := range s.Warnings {
		out.Warnings = append(out.Warnings, w.Error())
	}
	for i, line := range m.Plots {
		if s.Plots[i].Hidden {
			continue
		}
		p := plot{Values: make([]*float64, len(line)), Offset: m.PlotOffset[i], Color: s.Plots[i].Color}
		for j, x := range line {
			if finite(x) {
				p.Values[j] = &line[j]
			}
		}
		out.Plots = append(out.Plots, p)
	}
	for _, v := range m.HlinePrice {
		if finite(v) {
			out.Levels = append(out.Levels, v)
		}
	}
	for _, l := range m.Lines() {
		out.Segments = append(out.Segments, segment{l.X1, l.X2, l.Y1, l.Y2, false})
	}
	for _, b := range m.Boxes() {
		out.Segments = append(out.Segments, segment{b.Left, b.Right, b.Top, b.Bottom, true})
	}
	for _, l := range m.Labels() {
		if l.X < 0 || l.X >= len(req.Bars) {
			continue
		}
		y := l.Y
		if l.YLoc == pine.LocAboveBar {
			y = req.Bars[l.X].H
		}
		if l.YLoc == pine.LocBelowBar {
			y = req.Bars[l.X].L
		}
		if finite(y) {
			out.Labels = append(out.Labels, point{l.X, y, l.Text})
		}
	}
	for _, a := range m.AlertVals {
		for i, x := range a {
			if pine.Truth(x) {
				out.Alerts = append(out.Alerts, i)
			}
		}
	}
	if m.Strategy != nil {
		out.Trades = append(out.Trades, m.Strategy.Trades...)
		out.Curve = m.Strategy.EquityCurve
	}
	check(json.NewEncoder(os.Stdout).Encode(out))
}
