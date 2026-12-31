#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
static bool is_prime(int32_t n) {
    if (n < 2) { return false; }
    int32_t d = 2;
    while (d * d <= n) {
        if (n % d == 0) { return false; }
        d += 1;
    }
    return true;
}
int main(void) {
    int32_t count = 0;
    int32_t i = 0;
    while (i < 3000000) {
        if (is_prime(i)) { count += 1; }
        i += 1;
    }
    printf("%d\n", count);
    return 0;
}
