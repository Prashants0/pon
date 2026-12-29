#include <stdint.h>
#include <stdio.h>
static uint64_t next(uint64_t x0) {
    uint64_t x = x0;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    return x;
}
int main(void) {
    uint64_t x = 88172645463325252u;
    uint64_t sum = 0;
    uint32_t i = 0;
    while (i < 150000000) {
        x = next(x);
        sum = sum + x * 2685821657736338717u;
        i += 1;
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
