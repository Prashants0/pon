#include <stdint.h>
#include <stdio.h>
#define N 32771

static uint64_t total(const uint32_t *a, size_t n) {
    uint64_t s = 0;
    for (size_t i = 0; i < n; i++) s += a[i];
    return s;
}
int main(void) {
    uint32_t a[N];
    for (size_t i = 0; i < N; i++) a[i] = (uint32_t)i * 2654435761u;
    uint64_t s = 0;
    for (size_t i = 0; i < 4000; i++) {
        s += total(a, N);
        a[i * 7] = (uint32_t)s;
    }
    printf("%llu\n", (unsigned long long)s);
}
