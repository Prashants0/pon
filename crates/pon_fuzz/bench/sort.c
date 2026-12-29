#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void insertion(int32_t *s, size_t lo, size_t hi) {
    for (size_t i = lo + 1; i < hi; i++) {
        int32_t x = s[i];
        size_t j = i;
        while (j > lo && s[j - 1] > x) {
            s[j] = s[j - 1];
            j--;
        }
        s[j] = x;
    }
}
static void swap(int32_t *s, size_t i, size_t j) {
    int32_t t = s[i];
    s[i] = s[j];
    s[j] = t;
}
static void sort(int32_t *s, size_t lo, size_t hi) {
    if (hi - lo < 16) {
        insertion(s, lo, hi);
        return;
    }
    size_t mid = lo + (hi - lo) / 2;
    if (s[mid] < s[lo]) swap(s, mid, lo);
    if (s[hi - 1] < s[lo]) swap(s, hi - 1, lo);
    if (s[hi - 1] < s[mid]) swap(s, hi - 1, mid);
    int32_t p = s[mid];
    size_t i = lo, j = hi - 1;
    for (;;) {
        while (s[i] < p) i++;
        while (s[j] > p) j--;
        if (i >= j) break;
        swap(s, i, j);
        i++;
        j--;
    }
    sort(s, lo, j + 1);
    sort(s, j + 1, hi);
}
int main(void) {
    static int32_t a[50000];
    uint32_t seed = 12345;
    int64_t check = 0;
    for (size_t round = 0; round < 50; round++) {
        for (size_t i = 0; i < 50000; i++) {
            seed = seed * 1664525u + 1013904223u;
            a[i] = (int32_t)(seed >> 3) - 200000000;
        }
        sort(a, 0, 50000);
        for (size_t i = 1; i < 50000; i++)
            if (a[i - 1] > a[i]) abort();
        check += (int64_t)a[round * 100] * ((int64_t)round + 1);
    }
    printf("%lld\n", (long long)check);
}
