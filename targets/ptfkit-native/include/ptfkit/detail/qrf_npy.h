#ifndef PTFKIT_DETAIL_QRF_NPY_H
#define PTFKIT_DETAIL_QRF_NPY_H

#include <stdio.h>

/* Read the NPY v1.0 header written by the EU-PTF v2 importer. */
PTFKIT_MODEL_INLINE int ptfkit_detail_qrf_npy_header(FILE *stream, size_t *nodes) {
    unsigned char prefix[10];
    if (fread(prefix, 1, sizeof(prefix), stream) != sizeof(prefix) ||
        memcmp(prefix, "\x93NUMPY\x01\x00", 8) != 0) {
        return 0;
    }

    size_t length = prefix[8] + 256u * prefix[9];
    char header[512];
    if (length == 0 || length >= sizeof(header) || fread(header, 1, length, stream) != length ||
        header[length - 1] != '\n') {
        return 0;
    }

    /* The published dtype has no spaces inside its field names or type codes. */
    size_t next = 0;
    for (size_t i = 0; i + 1 < length; ++i) {
        if (header[i] != ' ') {
            header[next++] = header[i];
        }
    }
    header[next] = '\0';

    const char expected[] = "{'descr':[('left','<u4'),('right','<u4'),('feature','<u4'),"
                            "('value','<f8'),('sample','<f8')],'fortran_order':False,'shape':(";
    if (strncmp(header, expected, sizeof(expected) - 1) != 0) {
        return 0;
    }

    const char *shape = header + sizeof(expected) - 1;
    size_t count = 0;
    while (*shape >= '0' && *shape <= '9') {
        unsigned digit = (unsigned)(*shape++ - '0');
        if (count > (SIZE_MAX - digit) / 10u) {
            return 0;
        }
        count = 10u * count + digit;
    }

    if (count == 0 || strcmp(shape, ",),}") != 0) {
        return 0;
    }

    *nodes = count;
    return 1;
}
#endif
