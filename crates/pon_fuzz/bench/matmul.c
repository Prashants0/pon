#include <stdio.h>
#define N 120

static void multiply(const double a[N][N], const double b[N][N], double c[restrict N][N]) {
    for (size_t i = 0; i < N; i++)
        for (size_t j = 0; j < N; j++) {
            double s = 0.0;
            for (size_t k = 0; k < N; k++) s += a[i][k] * b[k][j];
            c[i][j] = s;
        }
}
int main(void) {
    double a[N][N] = {0}, b[N][N] = {0}, c[N][N] = {0};
    for (size_t i = 0; i < N; i++)
        for (size_t j = 0; j < N; j++) {
            a[i][j] = (double)(i * j % 7) / 7.0 - 0.25;
            b[i][j] = (double)(i + j * 3) / 240.0 - 0.75;
        }
    for (size_t round = 0; round < 60; round++) {
        multiply(a, b, c);
        for (size_t i = 0; i < N; i++) a[i][(i + round) % N] = c[i][i] / 100.0;
    }
    double trace = 0.0;
    for (size_t i = 0; i < N; i++) trace += c[i][i];
    printf("%.9f\n", trace);
}
