package main

import "fmt"

func main() {
	const n = 1000000
	isPrime := make([]int64, n+1)
	for i := 0; i <= n; i++ {
		isPrime[i] = 1
	}
	isPrime[0] = 0
	isPrime[1] = 0
	for p := 2; p*p <= n; p++ {
		if isPrime[p] == 1 {
			for m := p * p; m <= n; m += p {
				isPrime[m] = 0
			}
		}
	}
	var count, last int64
	for i := 2; i <= n; i++ {
		if isPrime[i] == 1 {
			count++
			last = int64(i)
		}
	}
	fmt.Printf("%d %d\n", count, last)
}
