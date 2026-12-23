package main

import (
	"fmt"
	"os"
	"strings"
)

func main() {
	data, err := os.ReadFile("/tmp/nami_bench_lines.txt")
	if err != nil {
		fmt.Println(err)
		os.Exit(1)
	}
	var matched, totalBytes int64
	for _, line := range strings.Split(string(data), "\n") {
		if len(line) > 0 {
			totalBytes += int64(len(line))
			if strings.Contains(line, "ERROR") {
				matched++
			}
		}
	}
	fmt.Printf("%d %d\n", matched, totalBytes)
}
