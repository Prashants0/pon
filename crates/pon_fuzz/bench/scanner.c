#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef enum { CODE, WORD, NUMBER, TEXT, SLASH, LINE, BLOCK } Kind;
typedef struct {
    Kind kind;
    union {
        size_t from;
        struct { uint32_t value; uint8_t dots; } number;
        struct { uint32_t quote; bool escaped; } text;
        struct { uint32_t depth, last; } block;
    };
} State;
typedef struct {
    size_t words, longest;
    uint64_t numbers, sum;
    size_t texts, comments, other;
} Found;

static bool digit(uint32_t c) { return c >= '0' && c <= '9'; }
static bool letter(uint32_t c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_'; }

static State step(State s, uint32_t c, size_t at, Found *found) {
    switch (s.kind) {
    case TEXT:
        if (s.text.escaped) s.text.escaped = false;
        else if (c == '\\') s.text.escaped = true;
        else if (c == s.text.quote) {
            found->texts++;
            return (State){CODE};
        }
        return s;
    case LINE: return c == '\n' ? (State){CODE} : s;
    case BLOCK:
        if (s.block.last == '*' && c == '/') {
            if (s.block.depth == 1) return (State){CODE};
            return (State){BLOCK, .block = {s.block.depth - 1, ' '}};
        }
        if (s.block.last == '/' && c == '*') return (State){BLOCK, .block = {s.block.depth + 1, ' '}};
        s.block.last = c;
        return s;
    case SLASH:
        if (c == '/') {
            found->comments++;
            return (State){LINE};
        }
        if (c == '*') {
            found->comments++;
            return (State){BLOCK, .block = {1, ' '}};
        }
        found->other++;
        break;
    case NUMBER:
        if (digit(c)) {
            s.number.value = s.number.value * 10 + (c - '0');
            return s;
        }
        if (c == '.' && s.number.dots == 0) {
            s.number.dots = 1;
            return s;
        }
        found->numbers++;
        found->sum += s.number.value;
        break;
    case WORD:
        if (letter(c) || digit(c)) return s;
        found->words++;
        if (at - s.from > found->longest) found->longest = at - s.from;
        break;
    case CODE: break;
    }
    if (c == '"' || c == '\'') return (State){TEXT, .text = {c, false}};
    if (c == '/') return (State){SLASH};
    if (digit(c)) return (State){NUMBER, .number = {c - '0', 0}};
    if (letter(c)) return (State){WORD, .from = at};
    if (c != ' ' && c != '\n') found->other++;
    return (State){CODE};
}

typedef struct { char *at; size_t cap, len; } Text;
static Text source(size_t n) {
    static const char *parts[] = {
        "let total_count = 40 + 2.5; ", "// a \"line\" of words\n", "if x1 < 10 { y /= 3 }\n", "\"some \\\"text\\\" here\" ", "/* one /* two */ * / 5 */ ", "'c' ", "print(value, 123456);\n",
        "while i != 0 { i -= 1 }\n",
    };
    Text s = {0};
    uint32_t x = 7;
    for (size_t i = 0; i < n; i++) {
        x = x * 1664525u + 1013904223u;
        const char *p = parts[(x >> 24) % 8];
        size_t m = strlen(p);
        if (s.len + m > s.cap) {
            size_t cap = s.cap * 2 > s.len + m ? s.cap * 2 : s.len + m;
            s.at = realloc(s.at, cap);
            if (!s.at) abort();
            s.cap = cap;
        }
        memcpy(s.at + s.len, p, m);
        s.len += m;
    }
    return s;
}
int main(void) {
    static const char *names[] = {"Code", "Word", "Number", "Text", "Slash", "Line", "Block"};
    Text t = source(200000);
    Found f = {0};
    State s = {CODE};
    for (int round = 0; round < 40; round++) {
        for (size_t i = 0; i < t.len; i++) s = step(s, (unsigned char)t.at[i], i, &f);
        s = step(s, '\n', t.len, &f);
    }
    printf("Found { words: %zu, longest: %zu, numbers: %" PRIu64 ", sum: %" PRIu64 ", texts: %zu, comments: %zu, other: %zu } %s\n",
           f.words, f.longest, f.numbers, f.sum, f.texts, f.comments, f.other, names[s.kind]);
    free(t.at);
}
