// Package httpx has the JSON helpers every handler uses.
package httpx

import (
	"encoding/json"
	"errors"
	"log"
	"net/http"
)

// MaxBody caps every request body.
const MaxBody = 64 << 10

// JSON writes v with the given status.
func JSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	if err := json.NewEncoder(w).Encode(v); err != nil {
		log.Printf("write response: %v", err)
	}
}

// Error writes {"error": msg}. msg is shown to the person, so keep it plain.
func Error(w http.ResponseWriter, status int, msg string) {
	JSON(w, status, map[string]string{"error": msg})
}

// LogError logs an error that is not shown to the person. Never pass emails or keys.
func LogError(where string, err error) { log.Printf("%s: %v", where, err) }

// Internal logs err (never shown) and writes a generic 500.
func Internal(w http.ResponseWriter, where string, err error) {
	LogError(where, err)
	Error(w, http.StatusInternalServerError, "Something went wrong on our side. Try again in a minute.")
}

// Decode reads a JSON body of at most MaxBody bytes into v. On failure it has already
// written a 400 or 413 and returns false.
func Decode(w http.ResponseWriter, r *http.Request, v any) bool {
	r.Body = http.MaxBytesReader(w, r.Body, MaxBody)
	if err := json.NewDecoder(r.Body).Decode(v); err != nil {
		var tooBig *http.MaxBytesError
		if errors.As(err, &tooBig) {
			Error(w, http.StatusRequestEntityTooLarge, "Request too large.")
		} else {
			Error(w, http.StatusBadRequest, "Request body must be JSON.")
		}
		return false
	}
	return true
}
