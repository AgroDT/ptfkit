#ifndef PTFKIT_TEST_QRF_H
#define PTFKIT_TEST_QRF_H

#include <stdlib.h>
#include <string.h>

static inline const char *ptfkit_qrf_test_directory(const char *source) {
    if (strcmp(source, "szabo_weynants_weber2021") == 0) {
        return getenv("PTFKIT_EUPTF2_WEIGHTS_DIR");
    }
    return NULL;
}

#endif
