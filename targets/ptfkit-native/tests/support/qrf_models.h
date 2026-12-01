#ifndef PTFKIT_TEST_QRF_MODELS_H
#define PTFKIT_TEST_QRF_MODELS_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static inline const char *qrf_test_directory(void) {
    const char *directory = getenv("PTFKIT_QRF_MODELS");
    if (!directory)
        fputs("QRF verification requires PTFKIT_QRF_MODELS; run mise run qrf:verify <models>\n",
              stderr);
    return directory;
}

static inline char *qrf_test_path(const char *directory, const char *name) {
    size_t size = strlen(directory) + strlen(name) + 7;
    char *path = (char *)malloc(size);
    if (!path) {
        fputs("cannot allocate QRF verification path\n", stderr);
        exit(EXIT_FAILURE);
    }
    snprintf(path, size, "%s/%s.ptfq", directory, name);
    return path;
}
#endif
