checksum = 0
for round in range(3):
    nums = []
    for i in range(200000):
        nums.append(i + round)
    while nums:
        checksum += nums.pop() % 97
strs = []
for i in range(50000):
    strs.append(f"item_{i}")
while strs:
    checksum += len(strs.pop())
print(checksum)
