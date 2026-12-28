nums = []
n = 500_000
for i in range(n):
    nums.append(i)
evens = [x for x in nums if x % 2 == 0]
scaled = [x * 3 + 1 for x in evens]
total = 0
for v in scaled:
    total += v
print(total)
