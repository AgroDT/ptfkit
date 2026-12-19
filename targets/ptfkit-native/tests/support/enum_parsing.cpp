#include <optional>
#include <string_view>

import ptfkit;

static_assert(ptfkit::soil::usda_texture_class_from_string("loamy_sand") ==
              ptfkit::soil::UsdaTextureClass::LoamySand);
static_assert(noexcept(ptfkit::soil::usda_texture_class_from_string(std::string_view{})));
static_assert(ptfkit::williams1992::texture_class_from_string("class_1") ==
              ptfkit::williams1992::TextureClass::Class1);
static_assert(!ptfkit::williams1992::texture_class_from_string("1"));
static_assert(ptfkit::estimate_from_string("log10") == ptfkit::Estimate::Log10);

constexpr bool rejects_invalid_names() {
    constexpr std::string_view invalid[] = {
        "",           "unknown",     "LoamySand",   "LOAMY_SAND",
        "Loamy sand", " loamy_sand", "loamy_sand ", std::string_view("sand\0x", 6)};
    for (auto value : invalid) {
        if (ptfkit::soil::usda_texture_class_from_string(value)) {
            return false;
        }
    }
    return true;
}
static_assert(rejects_invalid_names());

int main() {}
