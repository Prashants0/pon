#include <stdint.h>
#include <stdio.h>
#define N 32771

static size_t count(const int32_t *a, size_t n, int32_t limit) {
    size_t total = 0;
    for (size_t i = 0; i < n; i++) total += a[i] > limit;
    return total;
}
int main(void) {
    int32_t a[N];
    for (size_t i = 0; i < N; i++) a[i] = (int32_t)((uint32_t)i * 123456789u);
    size_t s = 0;
    for (size_t i = 0; i < 3000; i++) {
        s += count(a, N, a[i]);
        a[i * 9] = (int32_t)s;
    }
    printf("%zu\n", s);
}
