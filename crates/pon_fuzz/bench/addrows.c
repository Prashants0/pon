#include <stdio.h>
#define N 16387

static void add(double *restrict a, const double *b, size_t n) {
    for (size_t i = 0; i < n; i++) a[i] += b[i];
}
int main(void) {
    double a[N] = {0}, b[N];
    for (size_t i = 0; i < N; i++) b[i] = (double)(i % 97) / 97.0;
    for (size_t i = 0; i < 5000; i++) {
        add(a, b, N);
        b[i] = a[i] / 1000.0;
    }
    double s = 0.0;
    for (size_t i = 0; i < N; i++) s += a[i];
    printf("%.6f\n", s);
}
