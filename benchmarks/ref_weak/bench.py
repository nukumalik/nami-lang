import weakref

class Node:
    __slots__ = ("id", "child", "parent", "__weakref__")
    def __init__(self, id, parent=None):
        self.id = id
        self.child = None
        self.parent = parent

checksum = 0
for i in range(1_000_000):
    parent = Node(i)
    child = Node(i + 1, weakref.ref(parent))
    parent.child = child
    p = child.parent()
    if p is not None:
        checksum += p.id

print(checksum)
