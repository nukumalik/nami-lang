import asyncio

async def work(x):
    return (x * 3 + 1) % 97

async def main():
    total = 0
    for i in range(100000):
        total += await work(i)
    print(total)

asyncio.run(main())
