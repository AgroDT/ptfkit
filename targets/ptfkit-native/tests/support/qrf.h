#ifndef PTFKIT_TEST_QRF_H
#define PTFKIT_TEST_QRF_H

#include <stdlib.h>
#include <string.h>

static inline const char *ptfkit_qrf_test_directory(const char *source) {
    if (strcmp(source, "szabo_weynants_weber2021") == 0) {
        const char *directory = getenv("PTFKIT_EUPTF2_WEIGHTS_DIR");
        if (directory != NULL) {
            return directory;
        }
    }

    const char prefix[] = "PTFKIT_TEST_WEIGHTS_";
    size_t source_length = strlen(source) + 1;
    char *variable = (char *)malloc(sizeof(prefix) - 1 + source_length);
    if (variable == NULL) {
        return NULL;
    }

    memcpy(variable, prefix, sizeof(prefix) - 1);
    memcpy(variable + sizeof(prefix) - 1, source, source_length);
    const char *directory = getenv(variable);
    free(variable);
    return directory;
}

#endif
