pi = 3.14159
last = ""
for i in range(100000):
    last = f"{i:06d}:{i:04x}:{pi:.2f}"
print(last)
