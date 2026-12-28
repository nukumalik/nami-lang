package main

import (
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"strings"
)

func main() {
	key := []byte("nami-benchmark-secret-key-2026")
	msg := []byte("payload:user=42;role=admin;ts=1766900000")
	hits := 0
	last := ""
	for i := 0; i < 20000; i++ {
		sum := sha256.Sum256(msg)
		hHex := hex.EncodeToString(sum[:])
		m := hmac.New(sha256.New, key)
		m.Write([]byte(hHex))
		mac := hex.EncodeToString(m.Sum(nil))
		if strings.HasPrefix(mac, "0") || strings.HasPrefix(mac, "1") || strings.HasPrefix(mac, "a") || strings.HasPrefix(mac, "b") {
			hits++
		}
		last = mac
	}
	fmt.Printf("%d %s\n", hits, last[:16])
}
