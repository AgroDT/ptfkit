module;
#include <ptfkit/ptfkit.h>

#include <stdexcept>
export module ptfkit.models;
export namespace ptfkit {
class QrfModelError : public std::invalid_argument {
  public:
    explicit QrfModelError(ptfkit_model_status)
        : std::invalid_argument("invalid model or predictors") {}
};
} // namespace ptfkit

export namespace ptfkit {
class Euptf2Model {
    const ::ptfkit_euptf2_model *handle_;
    explicit Euptf2Model(const ::ptfkit_euptf2_model *handle) : handle_(handle) {}

  public:
    static Euptf2Model builtin(const char *name) {
        auto handle = ::ptfkit_euptf2_builtin(name);
        if (!handle)
            throw QrfModelError(PTFKIT_MODEL_INPUT);
        return Euptf2Model(handle);
    }
#include <ptfkit/detail/euptf2_methods.inc>
};
} // namespace ptfkit
