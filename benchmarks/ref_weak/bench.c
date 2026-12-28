#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct Node Node;
struct Node {
    int64_t strong_rc;
    int64_t weak_rc;
    int64_t id;
    Node* child;
    Node* parent;
};

static inline Node* node_new(int64_t id, Node* parent) {
    Node* n = (Node*)malloc(sizeof(Node));
    if (!n) exit(1);
    n->strong_rc = 1;
    n->weak_rc = 1;
    n->id = id;
    n->child = NULL;
    if (parent) parent->weak_rc++;
    n->parent = parent;
    return n;
}

static inline void node_weak_release(Node** w) {
    if (*w) {
        if (--((*w)->weak_rc) == 0) free(*w);
        *w = NULL;
    }
}

static inline void node_release(Node** p) {
    if (*p && --((*p)->strong_rc) == 0) {
        Node* box = *p;
        *p = NULL;
        node_release(&box->child);
        node_weak_release(&box->parent);
        node_weak_release(&box);
    }
}

static inline Node* node_weak_load(Node* w) {
    if (w && w->strong_rc > 0) {
        w->strong_rc++;
        return w;
    }
    return NULL;
}

static volatile Node* g_sink = NULL;

static inline void black_box_node(Node* p) {
#if defined(__GNUC__) || defined(__clang__)
    __asm__ __volatile__("" : "+r"(p) : : "memory");
#else
    g_sink = p;
#endif
}

int main(void) {
    int64_t checksum = 0;
    for (int64_t i = 0; i < 1000000; i++) {
        Node* parent = node_new(i, NULL);
        Node* child = node_new(i + 1, parent);
        black_box_node(parent);
        black_box_node(child);
        child->strong_rc++;
        parent->child = child;
        Node* p = node_weak_load(child->parent);
        if (p) {
            checksum += p->id;
            node_release(&p);
        }
        node_release(&child);
        node_release(&parent);
    }
    printf("%" PRId64 "\n", checksum);
    return 0;
}
