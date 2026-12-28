n = 1_000_000
is_prime = [1] * (n + 1)
is_prime[0] = 0
is_prime[1] = 0
p = 2
while p * p <= n:
    if is_prime[p] == 1:
        for m in range(p * p, n + 1, p):
            is_prime[m] = 0
    p += 1
count = 0
last = 0
for i in range(2, n + 1):
    if is_prime[i] == 1:
        count += 1
        last = i
print(f"{count} {last}")
