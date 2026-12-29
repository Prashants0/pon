#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *at; size_t cap, len; } Text;
typedef struct { Text *at; size_t cap, len; } Texts;
typedef struct { uint32_t *at; size_t cap, len; } Counts;
typedef struct { size_t *slots; Texts words; Counts counts; } Table;

static void *grow(void *at, size_t *cap, size_t need, size_t size) {
    if (need <= *cap) return at;
    size_t n = *cap ? *cap * 2 : 4;
    while (n < need) n *= 2;
    at = realloc(at, n * size);
    if (!at) abort();
    *cap = n;
    return at;
}
static void append(Text *t, const char *s, size_t n) {
    t->at = grow(t->at, &t->cap, t->len + n, 1);
    memcpy(t->at + t->len, s, n);
    t->len += n;
}
static uint32_t hash(const char *s, size_t n) {
    uint32_t h = 2166136261u;
    for (size_t i = 0; i < n; i++) h = (h ^ (unsigned char)s[i]) * 16777619u;
    return h;
}
static void count(Table *t, const char *s, size_t n) {
    size_t at = hash(s, n) % 4096;
    while (t->slots[at] != 0) {
        size_t k = t->slots[at] - 1;
        if (t->words.at[k].len == n && memcmp(t->words.at[k].at, s, n) == 0) {
            t->counts.at[k]++;
            return;
        }
        at = (at + 1) % 4096;
    }
    Text w = {0};
    if (n) append(&w, s, n);
    t->words.at = grow(t->words.at, &t->words.cap, t->words.len + 1, sizeof(Text));
    t->words.at[t->words.len++] = w;
    t->counts.at = grow(t->counts.at, &t->counts.cap, t->counts.len + 1, sizeof(uint32_t));
    t->counts.at[t->counts.len++] = 1;
    t->slots[at] = t->words.len;
}
static Text text(size_t n) {
    static const char *parts[] = {"ka", "lo", "mi", "ne", "ru", "so", "ti", "va"};
    Text s = {0};
    uint32_t x = 7;
    for (size_t i = 0; i < n; i++) {
        x = x * 1664525u + 1013904223u;
        uint32_t k = x >> 20;
        append(&s, parts[k & 7], 2);
        append(&s, parts[k >> 3 & 7], 2);
        if (k & 64) append(&s, parts[k >> 7 & 7], 2);
        append(&s, " ", 1);
    }
    return s;
}
int main(void) {
    Text t = text(200000);
    uint64_t check = 0;
    for (int round = 0; round < 30; round++) {
        Table table = {calloc(4096, sizeof(size_t)), {0}, {0}};
        if (!table.slots) abort();
        size_t from = 0;
        for (size_t i = 0; i <= t.len; i++)
            if (i == t.len || t.at[i] == ' ') {
                count(&table, t.at + from, i - from);
                from = i + 1;
            }
        for (size_t i = 0; i < table.words.len; i++) check += (uint64_t)(table.words.at[i].len * i) * table.counts.at[i];
        check += table.words.len;
        for (size_t i = 0; i < table.words.len; i++) free(table.words.at[i].at);
        free(table.words.at);
        free(table.counts.at);
        free(table.slots);
    }
    free(t.at);
    printf("%llu\n", (unsigned long long)check);
}
