package main

import (
	"encoding/json"
	"fmt"
	"os"
)

func main() {
	payload := []byte(`{"name":"Nami","version":2,"fast":true,"tags":["typed","arc","native"],"nested":{"a":10,"b":20,"c":30}}`)
	var checksum int64
	lastLen := 0
	for i := 0; i < 50000; i++ {
		var doc map[string]any
		if err := json.Unmarshal(payload, &doc); err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		if v, ok := doc["version"].(float64); ok {
			checksum += int64(v)
		}
		if nested, ok := doc["nested"].(map[string]any); ok {
			if a, ok := nested["a"].(float64); ok {
				checksum += int64(a)
			}
			if c, ok := nested["c"].(float64); ok {
				checksum += int64(c)
			}
		}
		if tags, ok := doc["tags"].([]any); ok {
			checksum += int64(len(tags))
		}
		out, err := json.Marshal(doc)
		if err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		lastLen = len(out)
	}
	fmt.Printf("%d %d\n", checksum, lastLen)
}
