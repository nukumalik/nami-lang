package main

import "fmt"

func classify(n int64) int64 {
	switch n {
	case 0:
		return 1
	case 1:
		return 3
	case 2:
		return 7
	case 3:
		return 13
	case 4:
		return 21
	case 5:
		return 31
	case 6:
		return 43
	default:
		return 5
	}
}

func main() {
	var acc int64
	for i := int64(0); i < 2000000; i++ {
		acc += classify(i % 8)
	}
	fmt.Println(acc)
}
