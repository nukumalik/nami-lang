class TreeNode:
    __slots__ = ("left", "right")
    def __init__(self, left=None, right=None):
        self.left = left
        self.right = right

def make_tree(depth):
    if depth == 0:
        return TreeNode()
    return TreeNode(make_tree(depth - 1), make_tree(depth - 1))

def check_tree(node):
    if node.left is not None and node.right is not None:
        return 1 + check_tree(node.left) + check_tree(node.right)
    return 1

min_depth = 4
max_depth = 14
total = check_tree(make_tree(max_depth + 1))
long_lived = make_tree(max_depth)
for depth in range(min_depth, max_depth + 1, 2):
    iterations = 1 << (max_depth - depth + min_depth)
    check = 0
    for _ in range(iterations):
        check += check_tree(make_tree(depth))
    total += check
total += check_tree(long_lived)
print(total)
