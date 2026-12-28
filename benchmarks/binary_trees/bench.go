package main

import "fmt"

type TreeNode struct {
	left  *TreeNode
	right *TreeNode
}

func makeTree(depth int) *TreeNode {
	if depth == 0 {
		return &TreeNode{}
	}
	return &TreeNode{
		left:  makeTree(depth - 1),
		right: makeTree(depth - 1),
	}
}

func checkTree(node *TreeNode) int64 {
	if node.left != nil && node.right != nil {
		return 1 + checkTree(node.left) + checkTree(node.right)
	}
	return 1
}

func main() {
	const minDepth = 4
	const maxDepth = 14
	total := checkTree(makeTree(maxDepth + 1))
	longLived := makeTree(maxDepth)
	for depth := minDepth; depth <= maxDepth; depth += 2 {
		iterations := 1 << (maxDepth - depth + minDepth)
		var check int64
		for i := 0; i < iterations; i++ {
			check += checkTree(makeTree(depth))
		}
		total += check
	}
	total += checkTree(longLived)
	fmt.Println(total)
}
