#ifndef PTFKIT_TEST_VERIFICATION_CASES_H
#define PTFKIT_TEST_VERIFICATION_CASES_H

#include "close_enough.h"
#include <stddef.h>

#ifdef __cplusplus
#include <optional>
#include <string_view>

extern "C" {
#endif

typedef struct {
    double absolute;
    double relative;
    const char *quantity;
    const char *unit;
    const char *source;
} ptfkit_test_tolerance;

struct yaml_document_s;
struct yaml_node_s;

typedef struct {
    struct yaml_document_s *document;
    const struct yaml_node_s *row;
    const char *file;
    const char *function;
    const char *id;
    void *context;
} ptfkit_test_case;

void ptfkit_test_cases_start(int argc, char **argv);
void ptfkit_test_run(const char *file, const char *function, int (*test)(ptfkit_test_case),
                     void *context);
int ptfkit_test_function_selected(const char *function);
int ptfkit_test_case_selected(const char *function, const char *id);
void ptfkit_test_report(const char *function, const char *id, int passed);
int ptfkit_test_cases_finish(void);

#define PTFKIT_TEST_CASES(file, function, context)                                                 \
    ptfkit_test_run(file, #function, test_##function, context)

double ptfkit_test_case_input(ptfkit_test_case sample, const char *name);
const char *ptfkit_test_case_choice(ptfkit_test_case sample, const char *name);
void ptfkit_test_case_invalid_enum(ptfkit_test_case sample, const char *field, const char *value);
double ptfkit_test_case_expected(ptfkit_test_case sample, const char *name);
const char *ptfkit_test_case_estimate(ptfkit_test_case sample);

#ifdef __cplusplus
}
#endif

static inline int ptfkit_test_check_expected(const char *file, int line, ptfkit_test_case sample,
                                             const char *field, double actual,
                                             ptfkit_test_tolerance policy) {
    return ptfkit_test_compare(file, line, actual, ptfkit_test_case_expected(sample, field),
                               policy.absolute, policy.relative, policy.quantity, policy.unit,
                               policy.source, sample.id);
}

#define check_expected(...) ptfkit_test_check_expected(__FILE__, __LINE__, __VA_ARGS__)

#define PTFKIT_TEST_PARSE_ENUM(sample, type, variable, field, text)                                \
    type variable;                                                                                 \
    do {                                                                                           \
        const char *enum_text = (text);                                                            \
        if (!type##_from_string(enum_text, &variable)) {                                           \
            ptfkit_test_case_invalid_enum(sample, field, enum_text);                               \
        }                                                                                          \
    } while (0)

#define PTFKIT_TEST_ENUM(sample, name, type)                                                       \
    PTFKIT_TEST_PARSE_ENUM(sample, type, input_##name, "inputs." #name,                            \
                           ptfkit_test_case_choice(sample, #name))

#define PTFKIT_TEST_ESTIMATE(sample)                                                               \
    PTFKIT_TEST_PARSE_ENUM(sample, ptfkit_estimate, estimate, "estimate",                          \
                           ptfkit_test_case_estimate(sample))

#endif
