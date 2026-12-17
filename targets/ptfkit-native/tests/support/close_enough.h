#ifndef PTFKIT_TEST_CLOSE_ENOUGH_H
#define PTFKIT_TEST_CLOSE_ENOUGH_H

#ifdef __cplusplus
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdlib.h>
#include <print>

inline double resolved_tolerance(double expected, double absolute, double relative) {
    return std::max({absolute, relative * std::abs(expected), 0.00000000000001});
}

inline bool is_close(double actual, double expected, double absolute, double relative) {
    return std::abs(actual - expected) <= resolved_tolerance(expected, absolute, relative);
}

inline int ptfkit_test_compare(const char *file, int line, double actual, double expected,
                               double absolute, double relative, const char *quantity,
                               const char *unit, const char *source, const char *case_id) {
    const double tolerance = resolved_tolerance(expected, absolute, relative);
    const double difference = std::abs(actual - expected);
    if (!is_close(actual, expected, absolute, relative)) {
        std::println(stderr,
                     "assertion failed: {}:{}: case={}, actual={}, expected={}, difference={}, "
                     "tolerance={}, quantity={}, unit={}, source={}",
                     file, line, case_id, actual, expected, difference, tolerance, quantity, unit,
                     source);
        return 0;
    }
    return 1;
}

#else
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

static inline double resolved_tolerance(double expected, double absolute, double relative) {
    return fmax(fmax(absolute, relative * fabs(expected)), 0.00000000000001);
}

static inline int is_close(double actual, double expected, double absolute, double relative) {
    return fabs(actual - expected) <= resolved_tolerance(expected, absolute, relative);
}

static inline int ptfkit_test_compare(const char *file, int line, double actual, double expected,
                                      double absolute, double relative, const char *quantity,
                                      const char *unit, const char *source, const char *case_id) {
    const double tolerance = resolved_tolerance(expected, absolute, relative);
    const double difference = fabs(actual - expected);
    if (!is_close(actual, expected, absolute, relative)) {
        fprintf(stderr,
                "assertion failed: %s:%d: case=%s, actual=%.17g, expected=%.17g, difference=%.17g, "
                "tolerance=%.17g, quantity=%s, unit=%s, source=%s\n",
                file, line, case_id, actual, expected, difference, tolerance, quantity, unit,
                source);
        return 0;
    }
    return 1;
}
#endif

#define check_close(...) ptfkit_test_compare(__FILE__, __LINE__, __VA_ARGS__)

#define assert_close(...)                                                                          \
    do {                                                                                           \
        if (!check_close(__VA_ARGS__)) {                                                           \
            exit(EXIT_FAILURE);                                                                    \
        }                                                                                          \
    } while (0)

#endif
