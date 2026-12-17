#include "verification_cases.h"

#include <errno.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <yaml.h>

typedef struct document_entry {
    struct document_entry *next;
    const char *file;
    yaml_document_t document;
} document_entry;

static document_entry *documents;
static const char *selected_function;
static const char *selected_id;
static size_t passed_count;
static size_t failed_count;

static _Noreturn void fail(const char *file, const char *function, const char *id,
                           const char *format, ...) {
    fprintf(stderr, "%s: %s", file, function);
    if (id) {
        fprintf(stderr, ": %s", id);
    }
    fputs(": ", stderr);
    va_list arguments;
    va_start(arguments, format);
    vfprintf(stderr, format, arguments);
    va_end(arguments);
    fputc('\n', stderr);
    exit(EXIT_FAILURE);
}

void ptfkit_test_cases_start(int argc, char **argv) {
    if (argc == 3) {
        selected_function = argv[1];
        selected_id = argv[2];
    } else if (argc != 1) {
        fprintf(stderr, "usage: %s [FUNCTION CASE_ID]\n", argv[0]);
        exit(EXIT_FAILURE);
    }
}

static int ptfkit_test_function_selected(const char *function) {
    return !selected_function || strcmp(function, selected_function) == 0;
}

int ptfkit_test_case_selected(const char *function, const char *id) {
    return ptfkit_test_function_selected(function) &&
           (!selected_id || strcmp(id, selected_id) == 0);
}

void ptfkit_test_report(const char *function, const char *id, int passed) {
    if (passed) {
        ++passed_count;
        printf("test %s::%s ... ok\n", function, id);
    } else {
        ++failed_count;
        fprintf(stderr, "test %s::%s ... FAILED\n", function, id);
    }
}

int ptfkit_test_cases_finish(void) {
    while (documents) {
        document_entry *entry = documents;
        documents = entry->next;
        yaml_document_delete(&entry->document);
        free(entry);
    }

    if (selected_id && !passed_count && !failed_count) {
        fprintf(stderr, "%s: unknown case ID %s\n", selected_function, selected_id);
        return EXIT_FAILURE;
    }

    printf("\n%zu passed, %zu failed\n", passed_count, failed_count);
    return failed_count ? EXIT_FAILURE : EXIT_SUCCESS;
}

static yaml_document_t *load_document(const char *file, const char *function) {
    for (document_entry *entry = documents; entry; entry = entry->next) {
        if (strcmp(entry->file, file) == 0) {
            return &entry->document;
        }
    }

    const char *root = PTFKIT_VERIFICATION_CASES_DIR "/";
    size_t length = strlen(root) + strlen(file) + 1;
    char *path = malloc(length);
    document_entry *entry = malloc(sizeof(*entry));
    yaml_parser_t parser;
    if (!path || !entry || !yaml_parser_initialize(&parser)) {
        fail(file, function, NULL, "cannot allocate YAML parser");
    }
    snprintf(path, length, "%s%s", root, file);
    FILE *stream = fopen(path, "rb");
    if (!stream) {
        fail(path, function, NULL, "%s", strerror(errno));
    }
    yaml_parser_set_input_file(&parser, stream);
    if (!yaml_parser_load(&parser, &entry->document)) {
        fail(path, function, NULL, "invalid YAML at line %zu: %s", parser.problem_mark.line + 1,
             parser.problem);
    }
    yaml_parser_delete(&parser);
    fclose(stream);
    free(path);

    entry->file = file;
    entry->next = documents;
    documents = entry;
    return &entry->document;
}

static const char *scalar(const yaml_node_t *node) {
    if (!node || node->type != YAML_SCALAR_NODE) {
        return NULL;
    }
    const char *value = (const char *)node->data.scalar.value;
    return strlen(value) == node->data.scalar.length ? value : NULL;
}

static const yaml_node_t *mapping_field(ptfkit_test_case sample, const yaml_node_t *mapping,
                                        const char *name) {
    if (!mapping || mapping->type != YAML_MAPPING_NODE) {
        fail(sample.file, sample.function, sample.id, "expected a YAML mapping");
    }
    for (const yaml_node_pair_t *pair = mapping->data.mapping.pairs.start;
         pair != mapping->data.mapping.pairs.top; ++pair) {
        const char *key = scalar(yaml_document_get_node(sample.document, pair->key));
        if (key && strcmp(key, name) == 0) {
            return yaml_document_get_node(sample.document, pair->value);
        }
    }
    return NULL;
}

void ptfkit_test_run(const char *file, const char *function, int (*test)(ptfkit_test_case),
                     void *context) {
    if (!ptfkit_test_function_selected(function)) {
        return;
    }

    yaml_document_t *document = load_document(file, function);
    ptfkit_test_case sample = {document, NULL, file, function, NULL, context};
    const yaml_node_t *verification =
        mapping_field(sample, yaml_document_get_root_node(document), function);
    const yaml_node_t *rows = mapping_field(sample, verification, "cases");
    if (!rows || rows->type != YAML_SEQUENCE_NODE) {
        fail(file, function, NULL, "expected a case list");
    }

    const yaml_node_item_t *first = rows->data.sequence.items.start;
    for (const yaml_node_item_t *item = first; item != rows->data.sequence.items.top; ++item) {
        sample.row = yaml_document_get_node(document, *item);
        sample.id = NULL;
        sample.id = scalar(mapping_field(sample, sample.row, "id"));
        if (!sample.id) {
            fail(file, function, NULL, "missing case ID at row %zu", (size_t)(item - first) + 1);
        }
        if (!selected_id || strcmp(sample.id, selected_id) == 0) {
            ptfkit_test_report(function, sample.id, test(sample));
        }
    }
}

static double number(ptfkit_test_case sample, const char *group, const char *name) {
    const yaml_node_t *section = mapping_field(sample, sample.row, group);
    const yaml_node_t *node = mapping_field(sample, section, name);
    const char *value = scalar(node);
    if (!value) {
        fail(sample.file, sample.function, sample.id, "%s.%s: expected a number", group, name);
    }
    const int negative = value[0] == '-';
    const char *digits = value + (negative || value[0] == '+');
    const int base = strncmp(digits, "0b", 2) == 0   ? 2
                     : strncmp(digits, "0o", 2) == 0 ? 8
                     : strncmp(digits, "0x", 2) == 0 ? 16
                                                     : 0;
    char *end;
    double result;
    int valid;
    if (base) {
        digits += 2;
        errno = 0;
        result = (double)strtoull(digits, &end, base);
        valid = end != digits && errno != ERANGE;
        if (negative) {
            result = -result;
        }
    } else {
        result = strtod(value, &end);
        valid = end != value;
    }
    if (!valid || *end || !isfinite(result)) {
        fail(sample.file, sample.function, sample.id, "%s.%s: expected a finite number", group,
             name);
    }
    return result;
}

double ptfkit_test_case_input(ptfkit_test_case sample, const char *name) {
    return number(sample, "inputs", name);
}

const char *ptfkit_test_case_choice(ptfkit_test_case sample, const char *name) {
    const yaml_node_t *inputs = mapping_field(sample, sample.row, "inputs");
    const char *value = scalar(mapping_field(sample, inputs, name));
    if (!value) {
        fail(sample.file, sample.function, sample.id, "inputs.%s: expected a string", name);
    }
    return value;
}

void ptfkit_test_case_invalid_enum(ptfkit_test_case sample, const char *field, const char *value) {
    fail(sample.file, sample.function, sample.id, "%s: unknown enum value '%s'", field, value);
}

double ptfkit_test_case_expected(ptfkit_test_case sample, const char *name) {
    return number(sample, "expected", name);
}

const char *ptfkit_test_case_estimate(ptfkit_test_case sample) {
    const yaml_node_t *node = mapping_field(sample, sample.row, "estimate");
    const char *value = node ? scalar(node) : "arithmetic";
    if (!value) {
        fail(sample.file, sample.function, sample.id, "estimate: expected a string");
    }
    return value;
}
