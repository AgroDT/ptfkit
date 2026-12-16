#include <ptfkit/ptfkit.h>
#include <stddef.h>

int main(void) {
    ptfkit_soil_usda_texture_class shared = ptfkit_soil_usda_texture_class_sand;
    if (!ptfkit_soil_usda_texture_class_from_string("loamy_sand", &shared) ||
        shared != ptfkit_soil_usda_texture_class_loamy_sand) {
        return 1;
    }

    williams1992_texture_class local = williams1992_texture_class_class_2;
    if (!williams1992_texture_class_from_string("class_1", &local) ||
        local != williams1992_texture_class_class_1 ||
        williams1992_texture_class_from_string("1", &local) ||
        local != williams1992_texture_class_class_1) {
        return 1;
    }

    ptfkit_estimate mode = PTFKIT_ESTIMATE_ARITHMETIC;
    if (!ptfkit_estimate_from_string("log10", &mode) || mode != PTFKIT_ESTIMATE_LOG10) {
        return 1;
    }

    const char *invalid[] = {NULL,         "",           "unknown",     "LoamySand",
                             "LOAMY_SAND", "Loamy sand", " loamy_sand", "loamy_sand "};
    for (size_t i = 0; i < sizeof invalid / sizeof *invalid; ++i) {
        if (ptfkit_soil_usda_texture_class_from_string(invalid[i], &shared) ||
            shared != ptfkit_soil_usda_texture_class_loamy_sand) {
            return 1;
        }
    }

    if (ptfkit_soil_usda_texture_class_from_string("sand", NULL) ||
        ptfkit_soil_usda_texture_class_from_string(NULL, NULL)) {
        return 1;
    }
    return 0;
}
