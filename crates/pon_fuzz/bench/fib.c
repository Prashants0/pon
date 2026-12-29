#include <stdint.h>
#include <stdio.h>
static uint64_t fib(uint32_t n) {
    if (n < 2) { return (uint64_t)n; }
    return fib(n - 1) + fib(n - 2);
}
int main(void) {
    printf("%llu\n", (unsigned long long)fib(40));
    return 0;
}
