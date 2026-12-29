#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *at; size_t cap, len; } Text;
typedef struct { Text name; uint32_t price; size_t tag_count; Text tags[3]; } Item;

static void append(Text *t, const char *s, size_t n) {
    if (t->cap - t->len < n) {
        size_t cap = t->cap * 2 > t->len + n ? t->cap * 2 : t->len + n;
        t->cap = cap < 8 ? 8 : cap;
        t->at = realloc(t->at, t->cap);
        if (!t->at) abort();
    }
    memcpy(t->at + t->len, s, n);
    t->len += n;
}
#define SAY(t, s) append(t, s, sizeof(s) - 1)
static Text text(const char *s) { Text t = {0}; append(&t, s, strlen(s)); return t; }

static void quoted(Text *out, const Text *s) {
    SAY(out, "\"");
    for (size_t i = 0; i < s->len; i++) {
        char c = s->at[i];
        if (c == '"' || c == '\\') SAY(out, "\\");
        append(out, &c, 1);
    }
    SAY(out, "\"");
}
static void number(Text *out, uint32_t n) {
    char digits[10];
    size_t i = 10;
    do digits[--i] = (char)('0' + n % 10); while (n /= 10);
    append(out, digits + i, 10 - i);
}
static Text json(const Item *items, size_t n) {
    Text out = {0};
    SAY(&out, "[");
    for (size_t i = 0; i < n; i++) {
        if (i > 0) SAY(&out, ", ");
        SAY(&out, "{\"name\": ");
        quoted(&out, &items[i].name);
        SAY(&out, ", \"price\": ");
        number(&out, items[i].price);
        SAY(&out, ", \"tags\": [");
        for (size_t k = 0; k < items[i].tag_count; k++) {
            if (k > 0) SAY(&out, ", ");
            quoted(&out, &items[i].tags[k]);
        }
        SAY(&out, "]}");
    }
    SAY(&out, "]");
    return out;
}
int main(void) {
    static const char *names[] = {"bolt", "a \"small\" nut", "washer", "back\\slash", "gear wheel"};
    static Item items[400];
    uint32_t x = 5;
    for (size_t i = 0; i < 400; i++) {
        x = x * 1664525u + 1013904223u;
        for (uint32_t k = 0; k < x >> 30; k++) items[i].tags[items[i].tag_count++] = text(names[((x >> 7) + k) % 5]);
        items[i].name = text(names[(x >> 12) % 5]);
        items[i].price = x >> 18;
        if (i % 50 == 0) items[i / 2].price++;
    }
    uint64_t check = 0;
    for (int round = 0; round < 1500; round++) {
        Text s = json(items, 400);
        for (size_t i = 0; i < s.len; i++) check += s.at[i] == ',';
        check = check * 7 + s.len;
        items[check % 400].price++;
        free(s.at);
    }
    printf("%llu\n", (unsigned long long)check);
}
