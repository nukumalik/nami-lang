package main

import (
	"fmt"
	"os"
	"regexp"
)

func main() {
	pattern := `[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}`
	sample := "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end."
	var totalMatches, totalLen int64
	for i := 0; i < 5000; i++ {
		re, err := regexp.Compile(pattern)
		if err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		if re.MatchString(sample) {
			totalMatches++
		}
		re2, err := regexp.Compile(pattern)
		if err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
		for _, m := range re2.FindAllString(sample, -1) {
			totalLen += int64(len(m))
		}
	}
	fmt.Printf("%d %d\n", totalMatches, totalLen)
}
