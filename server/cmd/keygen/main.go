// Command keygen prints a new Ed25519 key pair for signing license keys.
//
//	LICENSE_SIGNING_KEY  goes in the server's environment. Keep it secret.
//	LICENSE_PUBLIC_KEY   goes into the desktop app so it can check keys offline.
package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"encoding/base64"
	"fmt"
	"io"
	"os"
)

func run(w io.Writer) error {
	pub, priv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		return err
	}
	_, err = fmt.Fprintf(w, "# Server only, keep secret:\nLICENSE_SIGNING_KEY=%s\n# For the app:\nLICENSE_PUBLIC_KEY=%s\n",
		base64.StdEncoding.EncodeToString(priv.Seed()), base64.StdEncoding.EncodeToString(pub))
	return err
}

func main() {
	if err := run(os.Stdout); err != nil {
		fmt.Fprintln(os.Stderr, "keygen:", err)
		os.Exit(1)
	}
}
