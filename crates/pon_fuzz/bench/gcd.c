#include <stdint.h>
#include <stdio.h>
static uint64_t gcd(uint64_t a0, uint64_t b0) {
    uint64_t a = a0;
    uint64_t b = b0;
    while (b != 0) {
        uint64_t t = a % b;
        a = b;
        b = t;
    }
    return a;
}
int main(void) {
    uint64_t sum = 0;
    uint64_t a = 1;
    while (a < 3300) {
        uint64_t b = 1;
        while (b < 3300) {
            sum += gcd(a, b);
            b += 1;
        }
        a += 1;
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
