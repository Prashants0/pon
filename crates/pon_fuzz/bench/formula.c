#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *at; size_t len; } Text;
typedef enum { NUMBER, NAME, PLUS, MINUS, STAR, SLASH, OPEN, CLOSE } Kind;
typedef struct {
    Kind kind;
    union { int64_t number; Text name; };
} Token;
typedef enum { FINE, STRANGE, TOO_LARGE, UNKNOWN, UNEXPECTED, DIVIDE_BY_ZERO, END } Fault;
// What went wrong, with what belongs to it.
typedef struct {
    Fault fault;
    union { char strange; size_t at; Text name; Token token; };
} Trouble;
typedef struct { Token *at; size_t cap, len; } Tokens;
typedef struct { const char *name; int64_t value; } Name;
typedef struct { Tokens tokens; size_t at; const Name *names; size_t count; Trouble trouble; } Parser;

static Text copy(const char *s, size_t n) {
    Text t = {malloc(n ? n : 1), n};
    if (!t.at) abort();
    memcpy(t.at, s, n);
    return t;
}
static void push(Tokens *t, Token x) {
    if (t->len == t->cap) {
        t->cap = t->cap ? t->cap * 2 : 4;
        t->at = realloc(t->at, t->cap * sizeof(Token));
        if (!t->at) abort();
    }
    t->at[t->len++] = x;
}
static void free_tokens(Tokens *t) {
    for (size_t i = 0; i < t->len; i++)
        if (t->at[i].kind == NAME) free(t->at[i].name.at);
    free(t->at);
}
static bool digit(char c) { return c >= '0' && c <= '9'; }

static bool tokens(const char *s, size_t n, Tokens *out, Trouble *trouble) {
    size_t i = 0;
    while (i < n) {
        size_t from = i;
        char c = s[i++];
        Token t = {0};
        switch (c) {
        case ' ': continue;
        case '+': t.kind = PLUS; break;
        case '-': t.kind = MINUS; break;
        case '*': t.kind = STAR; break;
        case '/': t.kind = SLASH; break;
        case '(': t.kind = OPEN; break;
        case ')': t.kind = CLOSE; break;
        default:
            if (digit(c)) {
                int64_t v = 0;
                for (i = from; i < n && digit(s[i]); i++)
                    if (__builtin_mul_overflow(v, 10, &v) || __builtin_add_overflow(v, s[i] - '0', &v)) {
                        *trouble = (Trouble){TOO_LARGE, .at = from};
                        return false;
                    }
                t = (Token){NUMBER, .number = v};
            } else if (c >= 'a' && c <= 'z') {
                while (i < n && ((s[i] >= 'a' && s[i] <= 'z') || digit(s[i]) || s[i] == '_')) i++;
                t = (Token){NAME, .name = copy(s + from, i - from)};
            } else {
                *trouble = (Trouble){STRANGE, .strange = c};
                return false;
            }
        }
        push(out, t);
    }
    return true;
}

static const Token *peek(const Parser *p) { return p->at < p->tokens.len ? &p->tokens.at[p->at] : NULL; }
// The next token belongs to the caller.
static bool next(Parser *p, Token *out) {
    const Token *t = peek(p);
    p->at++;
    if (!t) return false;
    *out = *t;
    if (t->kind == NAME) out->name = copy(t->name.at, t->name.len);
    return true;
}
static bool fail(Parser *p, Trouble t) {
    p->trouble = t;
    return false;
}
static bool sum(Parser *p, int64_t *v);
static bool value(Parser *p, int64_t *v) {
    Token t;
    if (!next(p, &t)) return fail(p, (Trouble){END});
    switch (t.kind) {
    case NUMBER: *v = t.number; return true;
    case MINUS:
        if (!value(p, v)) return false;
        *v = (int64_t)(0 - (uint64_t)*v);
        return true;
    case NAME:
        for (size_t i = 0; i < p->count; i++)
            if (strlen(p->names[i].name) == t.name.len && memcmp(p->names[i].name, t.name.at, t.name.len) == 0) {
                *v = p->names[i].value;
                free(t.name.at);
                return true;
            }
        return fail(p, (Trouble){UNKNOWN, .name = t.name});
    case OPEN:
        if (!sum(p, v)) return false;
        if (!next(p, &t)) return fail(p, (Trouble){END});
        if (t.kind == CLOSE) return true;
        return fail(p, (Trouble){UNEXPECTED, .token = t});
    default: return fail(p, (Trouble){UNEXPECTED, .token = t});
    }
}
static bool product(Parser *p, int64_t *v) {
    if (!value(p, v)) return false;
    for (const Token *op; (op = peek(p)) && (op->kind == STAR || op->kind == SLASH);) {
        bool times = op->kind == STAR;
        int64_t w;
        p->at++;
        if (!value(p, &w)) return false;
        if (times) *v = (int64_t)((uint64_t)*v * (uint64_t)w);
        else if (w == 0) return fail(p, (Trouble){DIVIDE_BY_ZERO});
        else if (*v == INT64_MIN && w == -1) abort();
        else *v /= w;
    }
    return true;
}
static bool sum(Parser *p, int64_t *v) {
    if (!product(p, v)) return false;
    for (;;) {
        const Token *op = peek(p);
        if (!op || (op->kind != PLUS && op->kind != MINUS)) return true;
        bool plus = op->kind == PLUS;
        int64_t w;
        p->at++;
        if (!product(p, &w)) return false;
        *v = (int64_t)(plus ? (uint64_t)*v + (uint64_t)w : (uint64_t)*v - (uint64_t)w);
    }
}
static bool work_out(const char *s, const Name *names, size_t count, int64_t *v, Trouble *trouble) {
    Parser p = {.names = names, .count = count};
    bool ok = tokens(s, strlen(s), &p.tokens, trouble);
    if (ok) {
        Token t;
        ok = sum(&p, v);
        if (ok && next(&p, &t)) ok = fail(&p, (Trouble){UNEXPECTED, .token = t});
        *trouble = p.trouble;
    }
    free_tokens(&p.tokens);
    return ok;
}
static void free_trouble(Trouble *t) {
    if (t->fault == UNKNOWN) free(t->name.at);
    if (t->fault == UNEXPECTED && t->token.kind == NAME) free(t->token.name.at);
}
int main(void) {
    static const char *lines[] = {
        "1 + 2 * 3 - 4",
        "(width + 2) * (height - 3) / 7",
        "-(round * 31 + 7) * -2",
        "((((round))))/(1 + 1) - width * height",
        "10 / (width - 640)",
        "total_of_all + 12345678901234567890",
        "(1 + 2",
        "speed * 3",
        "3 $ 4",
        "total_of_all * total_of_all + round * (width - (height - 12)) / 9",
    };
    Name names[] = {{"width", 640}, {"height", 480}, {"round", 0}, {"total_of_all", 0}};
    int64_t total = 0, v;
    size_t bad = 0;
    Trouble t;
    for (int64_t round = 0; round < 150000; round++) {
        names[2].value = round;
        names[3].value = total % 1000;
        for (int i = 0; i < 10; i++) {
            if (work_out(lines[i], names, 4, &v, &t)) total = (int64_t)((uint64_t)total * 3 + (uint64_t)v);
            else {
                bad += t.fault == UNKNOWN ? t.name.len : t.fault == TOO_LARGE ? t.at : 1;
                free_trouble(&t);
            }
        }
    }
    printf("%" PRId64 " %zu\n", total, bad);
    for (int i = 0; i < 10; i++) {
        printf("%s = ", lines[i]);
        if (work_out(lines[i], names, 4, &v, &t)) printf("Ok(%" PRId64 ")\n", v);
        else {
            if (t.fault == STRANGE) printf("Err(Strange('%c'))\n", t.strange);
            else if (t.fault == TOO_LARGE) printf("Err(TooLarge { at: %zu })\n", t.at);
            else if (t.fault == UNKNOWN) printf("Err(Unknown(\"%.*s\"))\n", (int)t.name.len, t.name.at);
            else if (t.fault == DIVIDE_BY_ZERO) printf("Err(DivideByZero)\n");
            else if (t.fault == END) printf("Err(End)\n");
            else printf("Err(Unexpected)\n");
            free_trouble(&t);
        }
    }
}
