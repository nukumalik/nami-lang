package main

import "fmt"

func main() {
	pi := 3.14159
	last := ""
	for i := 0; i < 100000; i++ {
		last = fmt.Sprintf("%06d:%04x:%.2f", i, i, pi)
	}
	fmt.Println(last)
}
