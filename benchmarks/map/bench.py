m = {}
n = 200_000
for i in range(n):
    m[f"k{i}"] = i
total = 0
for i in range(n):
    v = m.get(f"k{i}")
    if v is not None:
        total += v
for i in range(0, n, 2):
    m.pop(f"k{i}", None)
print(f"{total} {len(m)}")
