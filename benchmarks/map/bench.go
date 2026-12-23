package main

import (
	"fmt"
	"strconv"
)

func main() {
	const n = 200000
	m := make(map[string]int64, 16)
	for i := 0; i < n; i++ {
		k := "k" + strconv.Itoa(i)
		m[k] = int64(i)
	}
	var sum int64
	for i := 0; i < n; i++ {
		k := "k" + strconv.Itoa(i)
		if v, ok := m[k]; ok {
			sum += v
		}
	}
	for i := 0; i < n; i += 2 {
		k := "k" + strconv.Itoa(i)
		delete(m, k)
	}
	fmt.Printf("%d %d\n", sum, len(m))
}
