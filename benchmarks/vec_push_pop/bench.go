package main

import (
	"fmt"
	"strconv"
)

func main() {
	var checksum int64
	for round := int64(0); round < 3; round++ {
		var nums []int64
		for i := int64(0); i < 200000; i++ {
			nums = append(nums, i+round)
		}
		for len(nums) > 0 {
			v := nums[len(nums)-1]
			nums = nums[:len(nums)-1]
			checksum += v % 97
		}
	}
	var strs []string
	for i := 0; i < 50000; i++ {
		strs = append(strs, "item_"+strconv.Itoa(i))
	}
	for len(strs) > 0 {
		s := strs[len(strs)-1]
		strs = strs[:len(strs)-1]
		checksum += int64(len(s))
	}
	fmt.Println(checksum)
}
