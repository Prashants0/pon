#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

static uint32_t fill(uint8_t *s, size_t len, uint32_t seed) {
    uint32_t r = seed;
    for (size_t i = 0; i < len; i++) {
        r = r * 1103515245u + 12345u;
        uint32_t k = (r >> 16) % 60;
        s[i] = k < 26 ? 97 + (uint8_t)k : k < 52 ? 65 + (uint8_t)(k - 26) : 32;
    }
    return r;
}
static void upper(uint8_t *s, size_t len) {
    for (size_t i = 0; i < len; i++)
        if (s[i] >= 97 && s[i] <= 122) s[i] -= 32;
}
static uint32_t words(const uint8_t *s, size_t len) {
    uint32_t n = 0;
    bool inside = false;
    for (size_t i = 0; i < len; i++) {
        bool letter = s[i] != 32;
        if (letter && !inside) n++;
        inside = letter;
    }
    return n;
}
static uint32_t hash(const uint8_t *s, size_t len, uint32_t start) {
    uint32_t h = start;
    for (size_t i = 0; i < len; i++) h = (h ^ s[i]) * 16777619u;
    return h;
}
int main(void) {
    uint8_t text[4096] = {0};
    uint32_t seed = 1, n = 0, h = 2166136261u;
    for (int round = 0; round < 4000; round++) {
        seed = fill(text, sizeof text, seed);
        n += words(text, sizeof text);
        upper(text, sizeof text);
        h = hash(text, sizeof text, h);
    }
    printf("%u %u\n", n, h);
}
