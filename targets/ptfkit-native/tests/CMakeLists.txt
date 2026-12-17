find_path(PTFKIT_LIBYAML_INCLUDE_DIR yaml.h REQUIRED)
find_library(PTFKIT_LIBYAML_LIBRARY NAMES yaml yaml-0 libyaml REQUIRED)

# The pinned Clang uses its own sysroot. Import the selected header without
# adding the host system headers to the compiler's search path.
configure_file("${PTFKIT_LIBYAML_INCLUDE_DIR}/yaml.h" "${CMAKE_CURRENT_BINARY_DIR}/libyaml/yaml.h" COPYONLY)
add_library(ptfkit_verification_cases STATIC support/verification_cases.c)
target_compile_features(ptfkit_verification_cases PRIVATE c_std_11)
target_include_directories(ptfkit_verification_cases PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/libyaml")
target_compile_definitions(ptfkit_verification_cases PRIVATE
    PTFKIT_VERIFICATION_CASES_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../../../specs/verification"
)
target_link_libraries(ptfkit_verification_cases PRIVATE "${PTFKIT_LIBYAML_LIBRARY}")

# Recheck which executables use the loader when their generated sources change.
file(GLOB verification_test_sources "${CMAKE_CURRENT_SOURCE_DIR}/c/*.c" "${CMAKE_CURRENT_SOURCE_DIR}/cpp/*.cpp")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${verification_test_sources})

function(ptfkit_add_native_tests case)
    cmake_parse_arguments(
        PARSE_ARGV 1 arg
        ""
        ""
        "SOURCES;LIBRARIES;PROPERTIES;COMPILE_FEATURES"
    )
    foreach(source ${arg_SOURCES})
        get_filename_component(name ${source} NAME_WE)
        set(target ${case}_${name})
        add_executable(${target} ${source})
        target_link_libraries(${target} PRIVATE ${arg_LIBRARIES})
        file(STRINGS "${source}" case_loader_include
            REGEX "^#include \"support/verification_cases.h\"" LIMIT_COUNT 1)
        if(case_loader_include)
            target_link_libraries(${target} PRIVATE ptfkit_verification_cases)
        endif()
        if(arg_PROPERTIES)
            set_target_properties(${target} PROPERTIES ${arg_PROPERTIES})
        endif()
        if(arg_COMPILE_FEATURES)
            target_compile_features(${target} PRIVATE ${arg_COMPILE_FEATURES})
        endif()
        add_test(NAME ${target} COMMAND ${target})
        if(name MATCHES "^qrf_")
            set_tests_properties(${target} PROPERTIES LABELS qrf SKIP_RETURN_CODE 77)
        endif()
    endforeach()
endfunction()

function(ptfkit_add_comparator_test language target)
    set(source "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/support/comparator.c")
    # Source LANGUAGE properties are scoped to the calling directory. C and C++
    # register this source from separate subdirectories to keep their modes independent.
    set_source_files_properties("${source}" PROPERTIES LANGUAGE ${language})
    add_executable(${target} "${source}")
    target_link_libraries(${target} PRIVATE ptfkit::c)
    set_target_properties(${target} PROPERTIES
        C_STANDARD 11 C_STANDARD_REQUIRED ON C_EXTENSIONS OFF
        CXX_STANDARD 23 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF
    )
    add_test(NAME ${target} COMMAND ${target})
    foreach(case IN ITEMS absolute relative negative zero guard nan)
        add_test(NAME ${target}_reject_${case}
            COMMAND ${CMAKE_COMMAND}
                "-DEXECUTABLE=$<TARGET_FILE:${target}>"
                "-DCASE=${case}"
                -P "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/support/check_rejection.cmake"
        )
    endforeach()
endfunction()

include_directories(${CMAKE_CURRENT_SOURCE_DIR})

add_subdirectory(c)

include(CheckLanguage)
check_language(CXX)
if(CMAKE_CXX_COMPILER)
    enable_language(CXX)
    add_subdirectory(cpp_fallback)
endif()

if(PTFKIT_BUILD_CPP_MODULES)
    add_subdirectory(cpp)
endif()
