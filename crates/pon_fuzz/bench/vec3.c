#include <math.h>
#include <stdint.h>
#include <stdio.h>
typedef struct { double x, y, z; } Vec3;
typedef struct { Vec3 center; double radius; } Sphere;

static Vec3 vec(double x, double y, double z) { return (Vec3){x, y, z}; }
static Vec3 add(Vec3 a, Vec3 b) { return vec(a.x + b.x, a.y + b.y, a.z + b.z); }
static Vec3 sub(Vec3 a, Vec3 b) { return vec(a.x - b.x, a.y - b.y, a.z - b.z); }
static Vec3 scale(Vec3 a, double k) { return vec(a.x * k, a.y * k, a.z * k); }
static double dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static Vec3 unit(Vec3 a) { return scale(a, 1.0 / sqrt(dot(a, a))); }

static double hit(const Sphere *s, Vec3 from, Vec3 dir) {
    Vec3 oc = sub(from, s->center);
    double b = dot(oc, dir);
    double d = b * b - dot(oc, oc) + s->radius * s->radius;
    return d < 0.0 ? -1.0 : -b - sqrt(d);
}
static double shade(const Sphere *world, size_t len, Vec3 from, Vec3 dir, uint32_t depth) {
    double best = 1e30;
    size_t which = len;
    for (size_t i = 0; i < len; i++) {
        double t = hit(&world[i], from, dir);
        if (t > 1e-6 && t < best) {
            best = t;
            which = i;
        }
    }
    if (which == len) return 0.5 + 0.5 * dir.y;
    Vec3 p = add(from, scale(dir, best));
    Vec3 n = unit(sub(p, world[which].center));
    double light = dot(n, vec(0.57735, 0.57735, -0.57735));
    double own = light > 0.0 ? light : 0.0;
    if (depth == 0) return own;
    Vec3 bounce = sub(dir, scale(n, 2.0 * dot(dir, n)));
    return 0.7 * own + 0.3 * shade(world, len, p, bounce, depth - 1);
}
int main(void) {
    Sphere world[4] = {
        {{0.0, 0.0, 5.0}, 1.0},
        {{1.5, 0.5, 4.0}, 0.7},
        {{-1.5, -0.3, 4.5}, 0.8},
        {{0.0, -101.0, 5.0}, 100.0},
    };
    int size = 1200;
    double sum = 0.0;
    for (int row = 0; row < size; row++)
        for (int col = 0; col < size; col++) {
            Vec3 dir = unit(vec((double)col / size - 0.5, 0.5 - (double)row / size, 1.0));
            sum += shade(world, 4, vec(0.0, 0.0, 0.0), dir, 4);
        }
    printf("%.9f\n", sum);
}
