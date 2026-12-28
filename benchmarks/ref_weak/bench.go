package main

import "fmt"

type Node struct {
	id     int64
	child  *Node
	parent *Node
}

func main() {
	var checksum int64
	for i := int64(0); i < 1000000; i++ {
		parent := &Node{id: i}
		child := &Node{id: i + 1, parent: parent}
		parent.child = child
		if p := child.parent; p != nil {
			checksum += p.id
		}
	}
	fmt.Println(checksum)
}
