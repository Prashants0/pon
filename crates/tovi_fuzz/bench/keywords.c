#include <stdio.h>
#include <string.h>

typedef enum { LET, FN, IF, ELSE, WHILE, RETURN, TRUE, FALSE, NAME, NUMBER, SIGN } Kind;

static int is(const char *s, size_t n, const char *word) { return n == strlen(word) && memcmp(s, word, n) == 0; }
static Kind kind(const char *s, size_t n) {
    if (is(s, n, "let")) return LET;
    if (is(s, n, "fn")) return FN;
    if (is(s, n, "if")) return IF;
    if (is(s, n, "else")) return ELSE;
    if (is(s, n, "while")) return WHILE;
    if (is(s, n, "return")) return RETURN;
    if (is(s, n, "true")) return TRUE;
    if (is(s, n, "false")) return FALSE;
    if (*s >= '0' && *s <= '9') return NUMBER;
    if ((*s >= 'a' && *s <= 'z') || *s == '_') return NAME;
    return SIGN;
}
int main(void) {
    static const char source[] =
        "fn area ( width , height ) {\n"
        "let total = width * height ;\n"
        "if total > 100 { return true ; } else {\n"
        "while total < 7 { let step_size = 5 ; total += step_size ; }\n"
        "}\n"
        "return false ;\n"
        "}\n"
        "// nothing here\n"
        "fn main ( ) { let answer = area ( 12 , 34 ) ; if answer == true { print ( answer ) ; } }";
    size_t counts[11] = {0}, longest_n = 0, comments = 0;
    const char *longest = "";
    for (size_t round = 0; round < 150000; round++) {
        const char *at = source, *end = source + sizeof source - 1;
        while (at < end) {
            const char *stop = memchr(at, '\n', (size_t)(end - at));
            if (!stop) stop = end;
            if (stop - at >= 2 && memcmp(at, "//", 2) == 0) {
                comments++;
                at = stop + 1;
                continue;
            }
            for (;;) {
                const char *p = at;
                while (p < stop && *p != ' ') p++;
                size_t n = (size_t)(p - at);
                Kind k = kind(at, n);
                counts[k]++;
                if (k == NAME && n > longest_n) longest = at, longest_n = n;
                if (p == stop) break;
                at = p + 1;
            }
            at = stop + 1;
        }
        counts[round % 11]++;
    }
    printf("[");
    for (int i = 0; i < 11; i++) printf(i ? ", %zu" : "%zu", counts[i]);
    printf("] %.*s %zu\n", (int)longest_n, longest, comments);
}
