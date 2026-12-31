#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *at; size_t cap, len; } Text;

static void add(Text *t, const char *s, size_t n) {
    if (t->cap - t->len < n) {
        size_t cap = t->cap ? t->cap * 2 : 16;
        while (cap - t->len < n) cap *= 2;
        t->at = realloc(t->at, t->cap = cap);
        if (!t->at) abort();
    }
    memcpy(t->at + t->len, s, n);
    t->len += n;
}
static void push(Text *t, char c) { add(t, &c, 1); }
static void line(Text *out, uint32_t i, const char *name) {
    char buf[32];
    add(out, name, strlen(name));
    push(out, '=');
    add(out, buf, (size_t)snprintf(buf, sizeof buf, "%u", i));
    add(out, buf, (size_t)snprintf(buf, sizeof buf, " %6u|%04x;", i * 7 % 1000, i & 0xffff));
    push(out, '\n');
}
int main(void) {
    const char *names[] = {"alpha", "beta", "gamma", "delta"};
    uint32_t check = 0;
    size_t bytes = 0;
    for (uint32_t round = 0; round < 18; round++) {
        Text out = {0};
        for (uint32_t i = 0; i < 40000; i++) line(&out, i * 31 + round, names[i % 4]);
        for (size_t i = 0; i < out.len; i++) check = check * 31 + (unsigned char)out.at[i];
        bytes += out.len;
        free(out.at);
    }
    printf("%zu %u\n", bytes, check);
}
