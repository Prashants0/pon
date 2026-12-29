#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint32_t *at; size_t cap, len; } Vec;

static void push(Vec *v, uint32_t x) {
    if (v->len == v->cap) {
        v->cap = v->cap ? v->cap * 2 : 4;
        v->at = realloc(v->at, v->cap * sizeof *v->at);
        if (!v->at) abort();
    }
    v->at[v->len++] = x;
}
static Vec fill(size_t n, uint32_t seed) {
    Vec v = {0};
    uint32_t x = seed;
    for (size_t i = 0; i < n; i++) {
        x = x * 1664525u + 1013904223u;
        push(&v, x >> 8);
    }
    return v;
}
static uint64_t sum(const uint32_t *v, size_t n) {
    uint64_t total = 0;
    for (size_t i = 0; i < n; i++) total += v[i];
    return total;
}
int main(void) {
    uint64_t total = 0;
    for (size_t round = 0; round < 50; round++) {
        Vec v = fill(1000000 - round, (uint32_t)round);
        total += sum(v.at, v.len) + v.at[round * 1000];
        free(v.at);
    }
    printf("%llu\n", (unsigned long long)total);
}
