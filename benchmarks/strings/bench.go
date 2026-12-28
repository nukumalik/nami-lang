package main

import "fmt"

func makeGreeting(name string, n int) string {
	msg := fmt.Sprintf("Hello, %s #%d", name, n)
	msg = msg + "!"
	return msg
}

func main() {
	last := ""
	for i := 0; i < 200000; i++ {
		g := makeGreeting("Nami", i)
		cp := g
		last = cp
	}
	fmt.Println(last)
}
