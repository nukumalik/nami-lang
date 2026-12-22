def make_greeting(name: str, n: int) -> str:
    msg = f"Hello, {name} #{n}"
    msg = f"{msg}!"
    return msg

last = ""
for i in range(200_000):
    g = make_greeting("Nami", i)
    copy = g
    last = copy
print(last)
