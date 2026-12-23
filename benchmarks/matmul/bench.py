n = 200
sz = n * n
a = [0.0] * sz
b = [0.0] * sz
c = [0.0] * sz
for i in range(n):
    for j in range(n):
        a[i * n + j] = ((i * 17 + j * 31) % 100) / 100.0
        b[i * n + j] = ((i * 29 + j * 13) % 100) / 100.0
for i in range(n):
    row_a = i * n
    for k in range(n):
        aik = a[row_a + k]
        row_b = k * n
        for j in range(n):
            c[row_a + j] += aik * b[row_b + j]
total = sum(c)
print(f"{total:.4f}")
