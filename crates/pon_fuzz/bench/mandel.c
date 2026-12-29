#include <stdint.h>
#include <stdio.h>
static int32_t escape(int64_t cx, int64_t cy, int32_t limit) {
    int64_t x = 0;
    int64_t y = 0;
    int32_t n = 0;
    while (n < limit) {
        int64_t xx = (x * x) >> 24;
        int64_t yy = (y * y) >> 24;
        if (xx + yy > 67108864) { return n; }
        y = ((x * y) >> 23) + cy;
        x = xx - yy + cx;
        n += 1;
    }
    return n;
}
int main(void) {
    int64_t total = 0;
    int64_t row = 0;
    while (row < 480) {
        int64_t col = 0;
        while (col < 640) {
            total += (int64_t)escape(col * 78643 - 33554432, row * 69905 - 16777216, 1500);
            col += 1;
        }
        row += 1;
    }
    printf("%lld\n", (long long)total);
    return 0;
}
