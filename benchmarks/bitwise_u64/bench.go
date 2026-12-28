package main

import "fmt"

func main() {
	var h uint64 = 14695981039346656037
	const prime uint64 = 1099511628211
	const mask uint64 = 0xff
	for i := uint64(0); i < 5000000; i++ {
		b := (i*131 + 17) & mask
		h = (h ^ b) * prime
		h = h ^ (h >> 32)
	}
	fmt.Printf("%016x\n", h)
}
