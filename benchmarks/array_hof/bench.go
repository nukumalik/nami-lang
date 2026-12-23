package main

import "fmt"

func main() {
	const n = 500000
	nums := make([]int64, 0, n)
	for i := int64(0); i < n; i++ {
		nums = append(nums, i)
	}
	evens := make([]int64, 0, n/2)
	for _, x := range nums {
		if x%2 == 0 {
			evens = append(evens, x)
		}
	}
	scaled := make([]int64, 0, len(evens))
	for _, x := range evens {
		scaled = append(scaled, x*3+1)
	}
	var sum int64
	for _, v := range scaled {
		sum += v
	}
	fmt.Println(sum)
}
