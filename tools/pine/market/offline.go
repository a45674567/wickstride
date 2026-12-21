// Minimal offline boundary for the OpenBar interpreter. No exchange clients.
package market

import "strings"

type Bar struct {
	T                  int64
	O, H, L, C, V, Buy float64
}

func FromTradingView(s string) string {
	return strings.TrimPrefix(strings.TrimSpace(s), "BINANCE:")
}
