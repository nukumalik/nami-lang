package main

import (
	"fmt"
	"os"
	"regexp"
)

func main() {
	pattern := `[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}`
	sample := "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end."
	re, err := regexp.Compile(pattern)
	if err != nil {
		fmt.Println(err)
		os.Exit(1)
	}
	var totalMatches, totalLen int64
	for i := 0; i < 5000; i++ {
		if re.MatchString(sample) {
			totalMatches++
		}
		for _, m := range re.FindAllString(sample, -1) {
			totalLen += int64(len(m))
		}
	}
	fmt.Printf("%d %d\n", totalMatches, totalLen)
}
