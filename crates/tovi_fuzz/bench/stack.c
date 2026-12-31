#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef enum { PUSH, ADD, MUL, SUB, DUP, SWAP, DROP, JUMP_IF_NOT_ZERO, HALT } Kind;
typedef struct { Kind kind; union { int64_t value; size_t to; }; } Op;
typedef struct { int64_t *at; size_t cap, len; } Stack;

static void push(Stack *s, int64_t v) {
    if (s->len == s->cap) {
        s->cap = s->cap ? s->cap * 2 : 4;
        s->at = realloc(s->at, s->cap * sizeof *s->at);
        if (!s->at) abort();
    }
    s->at[s->len++] = v;
}
static int64_t pop(Stack *s) {
    if (s->len == 0) abort();
    return s->at[--s->len];
}
static int64_t run(const Op *code, size_t n, int64_t start) {
    Stack s = {0};
    push(&s, start);
    size_t at = 0;
    while (at < n) {
        switch (code[at].kind) {
        case PUSH: push(&s, code[at].value); break;
        case ADD: { int64_t b = pop(&s), a = pop(&s); push(&s, (int64_t)((uint64_t)a + (uint64_t)b)); break; }
        case MUL: { int64_t b = pop(&s), a = pop(&s); push(&s, (int64_t)((uint64_t)a * (uint64_t)b)); break; }
        case SUB: { int64_t b = pop(&s), a = pop(&s); push(&s, (int64_t)((uint64_t)a - (uint64_t)b)); break; }
        case DUP: {
            if (s.len == 0) abort();
            push(&s, s.at[s.len - 1]);
            break;
        }
        case SWAP: {
            if (s.len < 2) abort();
            int64_t t = s.at[s.len - 1];
            s.at[s.len - 1] = s.at[s.len - 2];
            s.at[s.len - 2] = t;
            break;
        }
        case DROP: if (s.len) s.len--; break;
        case JUMP_IF_NOT_ZERO: if (s.len == 0 || s.at[--s.len] != 0) { at = code[at].to; continue; } break;
        case HALT: goto done;
        }
        at++;
    }
done:;
    uint64_t total = 0;
    while (s.len) total = total * 31 + (uint64_t)s.at[--s.len];
    free(s.at);
    return (int64_t)total;
}
int main(void) {
    static const Op code[] = {
        {PUSH, {7}}, {SWAP}, {DUP}, {PUSH, {5}}, {MUL}, {DROP}, {SWAP}, {DUP}, {PUSH, {3}}, {MUL}, {PUSH, {11}}, {ADD}, {SWAP}, {DROP}, {DUP}, {DUP}, {SUB}, {ADD},
        {DUP}, {PUSH, {1}}, {SWAP}, {DROP}, {DROP}, {SWAP}, {PUSH, {1}}, {SUB}, {DUP}, {JUMP_IF_NOT_ZERO, {2}}, {HALT},
    };
    uint64_t total = 0;
    for (int64_t round = 0; round < 20; round++) total = total * 7 + (uint64_t)run(code, sizeof code / sizeof *code, 300000 + round);
    printf("%lld\n", (long long)total);
}
