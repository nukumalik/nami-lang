package main

import "fmt"

func main() {
	const n = 200
	const sz = n * n
	a := make([]float64, sz)
	b := make([]float64, sz)
	c := make([]float64, sz)
	for i := 0; i < n; i++ {
		for j := 0; j < n; j++ {
			a[i*n+j] = float64((i*17+j*31)%100) / 100.0
			b[i*n+j] = float64((i*29+j*13)%100) / 100.0
		}
	}
	for i := 0; i < n; i++ {
		rowA := i * n
		for k := 0; k < n; k++ {
			aik := a[rowA+k]
			rowB := k * n
			for j := 0; j < n; j++ {
				c[rowA+j] += aik * b[rowB+j]
			}
		}
	}
	sum := 0.0
	for _, v := range c {
		sum += v
	}
	fmt.Printf("%.4f\n", sum)
}
