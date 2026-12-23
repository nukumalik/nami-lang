def classify(n: int) -> int:
    match n:
        case 0:
            return 1
        case 1:
            return 3
        case 2:
            return 7
        case 3:
            return 13
        case 4:
            return 21
        case 5:
            return 31
        case 6:
            return 43
        case _:
            return 5

acc = 0
for i in range(2000000):
    acc += classify(i % 8)
print(acc)
