package middleware

import (
	"log"
	"mime"
	"net"
	"net/http"
	"net/netip"
	"runtime/debug"
	"strconv"
	"strings"
	"sync"
	"time"

	"trace-server/httpx"
)

// CORS lets the website (origin, exactly) call the API with cookies. Other origins get
// no CORS headers, so browsers block them.
func CORS(origin string) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			w.Header().Add("Vary", "Origin")
			if r.Header.Get("Origin") == origin {
				h := w.Header()
				h.Set("Access-Control-Allow-Origin", origin)
				h.Set("Access-Control-Allow-Credentials", "true")
				if r.Method == http.MethodOptions && r.Header.Get("Access-Control-Request-Method") != "" {
					h.Set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
					h.Set("Access-Control-Allow-Headers", "Content-Type, Authorization, X-License-Key, X-Admin-Secret")
					h.Set("Access-Control-Max-Age", "600")
					w.WriteHeader(http.StatusNoContent)
					return
				}
			}
			next.ServeHTTP(w, r)
		})
	}
}

// ClientIP is the key per-client limits count by: the caller's address, with an IPv6
// address cut to its /64 (one home or VM gets a whole /64, so per-address IPv6 limits
// would be free to multiply). With trustProxy, and only when the connection comes from
// loopback or a private network (where our reverse proxy sits), the address is the last
// X-Forwarded-For value across all header lines: the one our proxy wrote. A client that
// reaches the port directly can't pick its own key.
func ClientIP(r *http.Request, trustProxy bool) string {
	if trustProxy && fromProxy(r.RemoteAddr) {
		if values := r.Header.Values("X-Forwarded-For"); len(values) > 0 {
			parts := strings.Split(values[len(values)-1], ",")
			if key, ok := limitKey(strings.Trim(strings.TrimSpace(parts[len(parts)-1]), "[]")); ok {
				return key
			}
		}
	}
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		host = r.RemoteAddr
	}
	if key, ok := limitKey(host); ok {
		return key
	}
	return host
}

// fromProxy says whether the connection comes from loopback or a private network.
func fromProxy(remote string) bool {
	host, _, err := net.SplitHostPort(remote)
	if err != nil {
		host = remote
	}
	addr, err := netip.ParseAddr(host)
	if err != nil {
		return false
	}
	addr = addr.Unmap()
	return addr.IsLoopback() || addr.IsPrivate()
}

func limitKey(raw string) (string, bool) {
	addr, err := netip.ParseAddr(raw)
	if err != nil {
		return "", false
	}
	addr = addr.Unmap().WithZone("")
	if addr.Is4() {
		return addr.String(), true
	}
	return netip.PrefixFrom(addr, 64).Masked().String(), true
}

// RateLimit allows n requests per IP per window (a fixed window per IP). It is in
// memory, so it is per server process.
type RateLimit struct {
	n          int
	window     time.Duration
	trustProxy bool
	now        func() time.Time

	mu        sync.Mutex
	hits      map[string]*bucket
	lastSweep time.Time
}

type bucket struct {
	start time.Time
	count int
}

// NewRateLimit makes a limiter.
func NewRateLimit(n int, window time.Duration, trustProxy bool) *RateLimit {
	if n <= 0 || window <= 0 {
		panic("middleware: NewRateLimit needs n > 0 and window > 0")
	}
	return &RateLimit{n: n, window: window, trustProxy: trustProxy, now: time.Now, hits: map[string]*bucket{}}
}

// allow counts one request from ip and returns how long to wait if over the limit.
func (rl *RateLimit) allow(ip string) (bool, time.Duration) {
	now := rl.now()
	rl.mu.Lock()
	defer rl.mu.Unlock()
	if now.Sub(rl.lastSweep) > rl.window {
		for k, b := range rl.hits {
			if now.Sub(b.start) >= rl.window {
				delete(rl.hits, k)
			}
		}
		rl.lastSweep = now
	}
	b := rl.hits[ip]
	if b == nil || now.Sub(b.start) >= rl.window {
		b = &bucket{start: now}
		rl.hits[ip] = b
	}
	if b.count >= rl.n {
		return false, b.start.Add(rl.window).Sub(now)
	}
	b.count++
	return true, 0
}

func (rl *RateLimit) size() int {
	rl.mu.Lock()
	defer rl.mu.Unlock()
	return len(rl.hits)
}

// Handler applies the limit, answering 429 with Retry-After.
func (rl *RateLimit) Handler(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if ok, wait := rl.allow(ClientIP(r, rl.trustProxy)); !ok {
			w.Header().Set("Retry-After", strconv.Itoa(int(wait.Seconds())+1))
			httpx.Error(w, http.StatusTooManyRequests, "Too many requests. Wait a minute and try again.")
			return
		}
		next.ServeHTTP(w, r)
	})
}

type statusWriter struct {
	http.ResponseWriter
	status int
}

func (s *statusWriter) WriteHeader(code int) {
	s.status = code
	s.ResponseWriter.WriteHeader(code)
}

// Log prints one line per request: method, path (never the query, which can hold a
// license key), status and duration. No emails, IPs or bodies.
func Log(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		start := time.Now()
		sw := &statusWriter{ResponseWriter: w, status: http.StatusOK}
		next.ServeHTTP(sw, r)
		log.Printf("%s %s %d %s", r.Method, r.URL.Path, sw.status, time.Since(start).Round(time.Millisecond))
	})
}

// Recover turns a panic into a 500 and logs the stack.
func Recover(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		defer func() {
			if v := recover(); v != nil {
				if v == http.ErrAbortHandler {
					panic(v)
				}
				log.Printf("panic: %v\n%s", v, debug.Stack())
				httpx.Error(w, http.StatusInternalServerError, "Something went wrong on our side. Try again in a minute.")
			}
		}()
		next.ServeHTTP(w, r)
	})
}

// SecurityHeaders sets headers every API response should carry.
func SecurityHeaders(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("Cache-Control", "no-store")
		h.Set("Referrer-Policy", "no-referrer")
		next.ServeHTTP(w, r)
	})
}

// RequireJSON answers 415 to any POST, PUT, PATCH or DELETE whose body isn't declared
// application/json. Browsers can't send that cross-site without a CORS preflight, which
// only SITE_ORIGIN passes, so a form on another site can't drive these endpoints.
func RequireJSON(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.Method {
		case http.MethodPost, http.MethodPut, http.MethodPatch, http.MethodDelete:
			if mt, _, err := mime.ParseMediaType(r.Header.Get("Content-Type")); err != nil || mt != "application/json" {
				httpx.Error(w, http.StatusUnsupportedMediaType, "Send the request body as application/json.")
				return
			}
		}
		next.ServeHTTP(w, r)
	})
}
