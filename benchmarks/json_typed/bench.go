package main

import (
	"encoding/json"
	"fmt"
	"os"
)

type Nested struct {
	A int64 `json:"a"`
	B int64 `json:"b"`
	C int64 `json:"c"`
}

type Payload struct {
	Name    string   `json:"name"`
	Version int64    `json:"version"`
	Fast    bool     `json:"fast"`
	Tags    []string `json:"tags"`
	Nested  Nested   `json:"nested"`
}

func main() {
	raw := []byte(`{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}`)
	var checksum int64
	lastLen := 0
	for i := 0; i < 50000; i++ {
		var doc Payload
		if err := json.Unmarshal(raw, &doc); err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		checksum += doc.Version + doc.Nested.A + doc.Nested.C + int64(len(doc.Tags))
		out, err := json.Marshal(doc)
		if err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		lastLen = len(out)
	}
	fmt.Printf("%d %d\n", checksum, lastLen)
}
