package main

import (
	"fmt"
	"os"
	"sync"
	"time"
)

func main() {
	path := "/tmp/nami_bench_io.txt"
	var wg sync.WaitGroup
	lengths := make([]int64, 4)
	errs := make([]error, 4)

	for i := 0; i < 4; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			time.Sleep(15 * time.Millisecond)
		}()
	}
	for i := 0; i < 4; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			data, err := os.ReadFile(path)
			if err != nil {
				errs[idx] = err
				return
			}
			lengths[idx] = int64(len(data))
		}(i)
	}

	var cpu int64
	for i := int64(0); i < 2000000; i++ {
		cpu += (i*3 + 1) % 97
	}
	wg.Wait()

	var totalBytes int64
	for i := 0; i < 4; i++ {
		if errs[i] != nil {
			fmt.Println(errs[i])
			os.Exit(1)
		}
		totalBytes += lengths[i]
	}
	fmt.Printf("%d %d\n", totalBytes, cpu)
}
