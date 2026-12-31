#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// A stable merge sort over sorted runs of 16, as a library would have it for one type.
static void insertion(int32_t *s, size_t n) {
    for (size_t i = 1; i < n; i++) {
        int32_t x = s[i];
        size_t j = i;
        while (j > 0 && s[j - 1] > x) {
            s[j] = s[j - 1];
            j--;
        }
        s[j] = x;
    }
}
static void merge(const int32_t *s, int32_t *out, size_t lo, size_t mid, size_t hi) {
    size_t i = lo, j = mid;
    for (size_t k = lo; k < hi; k++) out[k] = j >= hi || (i < mid && s[i] <= s[j]) ? s[i++] : s[j++];
}
static void sort(int32_t *s, size_t n) {
    if (n <= 20) {
        insertion(s, n);
        return;
    }
    for (size_t i = 0; i < n; i += 16) insertion(s + i, n - i < 16 ? n - i : 16);
    int32_t *other = malloc(n * sizeof *other), *from = s, *to = other;
    if (!other) abort();
    for (size_t w = 16; w < n; w *= 2) {
        for (size_t lo = 0; lo < n; lo += 2 * w) merge(from, to, lo, lo + w < n ? lo + w : n, lo + 2 * w < n ? lo + 2 * w : n);
        int32_t *t = from;
        from = to;
        to = t;
    }
    if (from != s) memcpy(s, from, n * sizeof *s);
    free(other);
}
static int32_t *numbers(size_t n, uint32_t seed, int few) {
    int32_t *v = malloc(n * sizeof *v);
    if (!v) abort();
    uint32_t x = seed;
    for (size_t i = 0; i < n; i++) {
        x = x * 1664525u + 1013904223u;
        int32_t k = (int32_t)(x >> 3) - 200000000;
        v[i] = few ? k % 100 : k;
    }
    return v;
}
int main(void) {
    int64_t check = 0;
    for (uint32_t round = 0; round < 30; round++) {
        int32_t *v = numbers(100000, round, round % 3 == 0);
        sort(v, 100000);
        for (size_t i = 1; i < 100000; i++)
            if (v[i - 1] > v[i]) abort();
        check += (int64_t)v[round * 100] * ((int64_t)round + 1);
        free(v);
        for (uint32_t k = 0; k < 2000; k++) {
            int32_t *w = numbers(20, round * 5000 + k, 0);
            sort(w, 20);
            check += w[10];
            free(w);
        }
    }
    printf("%lld\n", (long long)check);
}
