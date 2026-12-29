#include <stdio.h>
#include <stdlib.h>

static double **empty(size_t n) {
    double **m = malloc(n * sizeof *m);
    if (!m) abort();
    for (size_t i = 0; i < n; i++)
        if (!(m[i] = calloc(n, sizeof(double)))) abort();
    return m;
}
static void release(double **m, size_t n) {
    for (size_t i = 0; i < n; i++) free(m[i]);
    free(m);
}
static double **matrix(size_t n, size_t k) {
    double **m = empty(n);
    for (size_t i = 0; i < n; i++)
        for (size_t j = 0; j < n; j++) m[i][j] = (double)(i * k + j * j % 11) / 97.0 - 1.0;
    return m;
}
static double **multiply(double **a, double **b, size_t n) {
    double **c = empty(n);
    for (size_t i = 0; i < n; i++)
        for (size_t j = 0; j < n; j++) {
            double s = 0.0;
            for (size_t k = 0; k < n; k++) s += a[i][k] * b[k][j];
            c[i][j] = s / 100.0;
        }
    return c;
}
int main(void) {
    size_t n = 200;
    double **b = matrix(n, 3), **a = matrix(n, 5);
    for (size_t round = 0; round < 10; round++) {
        double **c = multiply(a, b, n);
        release(a, n);
        a = c;
        a[round][round] += 1.0;
    }
    double trace = 0.0;
    for (size_t i = 0; i < n; i++) trace += a[i][i];
    printf("%.6f\n", trace);
}
