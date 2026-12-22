sum_val = 0
for i in range(100_000_000):
    sum_val += (i * 3 + 1) % 97
print(sum_val)
