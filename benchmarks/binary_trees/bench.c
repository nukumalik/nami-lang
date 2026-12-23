#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct TreeNode {
    struct TreeNode* left;
    struct TreeNode* right;
} TreeNode;

static inline void black_box_ptr(TreeNode* p) {
#if defined(__GNUC__) || defined(__clang__)
    __asm__ __volatile__("" : "+r"(p) : : "memory");
#endif
}

static TreeNode* make_tree(int64_t depth) {
    TreeNode* n = (TreeNode*)malloc(sizeof(TreeNode));
    if (!n) exit(1);
    black_box_ptr(n);
    if (depth == 0) {
        n->left = NULL;
        n->right = NULL;
    } else {
        n->left = make_tree(depth - 1);
        n->right = make_tree(depth - 1);
    }
    return n;
}

static int64_t check_tree(TreeNode* node) {
    if (node->left && node->right) {
        return 1 + check_tree(node->left) + check_tree(node->right);
    }
    return 1;
}

static void free_tree(TreeNode* node) {
    if (!node) return;
    free_tree(node->left);
    free_tree(node->right);
    free(node);
}

int main(void) {
    const int64_t min_depth = 4;
    const int64_t max_depth = 14;
    const int64_t stretch_depth = max_depth + 1;
    TreeNode* stretch = make_tree(stretch_depth);
    int64_t total = check_tree(stretch);
    free_tree(stretch);

    TreeNode* long_lived = make_tree(max_depth);
    for (int64_t depth = min_depth; depth <= max_depth; depth += 2) {
        int64_t shift = max_depth - depth + min_depth;
        int64_t iterations = 1LL << shift;
        int64_t check = 0;
        for (int64_t i = 0; i < iterations; i++) {
            TreeNode* t = make_tree(depth);
            check += check_tree(t);
            free_tree(t);
        }
        total += check;
    }
    total += check_tree(long_lived);
    free_tree(long_lived);
    printf("%" PRId64 "\n", total);
    return 0;
}
