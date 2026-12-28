MASK64 = 0xFFFFFFFFFFFFFFFF
h = 14695981039346656037
prime = 1099511628211
mask = 0xFF

for i in range(5000000):
    b = (i * 131 + 17) & mask
    h = ((h ^ b) * prime) & MASK64
    h ^= h >> 32

print(f"{h:016x}")
