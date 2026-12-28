package main

import "fmt"

func main() {
	var sum int64
	for i := int64(0); i < 100000000; i++ {
		sum += (i*3 + 1) % 97
	}
	fmt.Println(sum)
}
