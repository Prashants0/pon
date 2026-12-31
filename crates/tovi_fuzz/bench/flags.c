#include <stdbool.h>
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
static Vec sieve(size_t limit) {
    bool *composite = calloc(limit, 1);
    if (!composite) abort();
    Vec primes = {0};
    for (size_t i = 2; i < limit; i++) {
        if (composite[i]) continue;
        push(&primes, (uint32_t)i);
        for (size_t j = i * i; j < limit; j += i) composite[j] = true;
    }
    free(composite);
    return primes;
}
int main(void) {
    uint64_t total = 0;
    for (size_t round = 0; round < 15; round++) {
        Vec primes = sieve(2000000 - round);
        total += (uint64_t)primes.len * primes.at[primes.len - 1 - round];
        free(primes.at);
    }
    printf("%llu\n", (unsigned long long)total);
}
