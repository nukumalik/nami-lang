package main

import "fmt"

func work(x int64, ch chan int64) {
	ch <- (x*3 + 1) % 97
}

func main() {
	ch := make(chan int64, 1)
	var sum int64
	for i := int64(0); i < 100000; i++ {
		go work(i, ch)
		sum += <-ch
	}
	fmt.Println(sum)
}
