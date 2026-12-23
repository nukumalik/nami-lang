import asyncio

def read_sync(path):
    with open(path, "r", encoding="utf-8") as f:
        return f.read()

async def main():
    path = "/tmp/nami_bench_io.txt"
    sleeps = [asyncio.sleep(0.015) for _ in range(4)]
    reads = [asyncio.to_thread(read_sync, path) for _ in range(4)]
    sleep_tasks = [asyncio.create_task(s) for s in sleeps]
    read_tasks = [asyncio.create_task(r) for r in reads]
    cpu = 0
    for i in range(2_000_000):
        cpu += (i * 3 + 1) % 97
    await asyncio.gather(*sleep_tasks)
    data = await asyncio.gather(*read_tasks)
    total_bytes = sum(len(d) for d in data)
    print(f"{total_bytes} {cpu}")

asyncio.run(main())
