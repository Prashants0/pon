#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

static uint32_t sieve(size_t limit) {
    bool composite[200000] = {0};
    uint32_t count = 0;
    for (size_t i = 2; i < limit; i++) {
        if (!composite[i]) {
            count++;
            for (size_t j = i * i; j < limit; j += i) composite[j] = true;
        }
    }
    return count;
}
int main(void) {
    uint32_t total = 0;
    for (size_t round = 0; round < 150; round++) total += sieve(200000 - round);
    printf("%u\n", total);
}
