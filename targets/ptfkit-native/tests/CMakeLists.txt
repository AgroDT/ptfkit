function(ptfkit_link_test_yaml target)
    find_package(PkgConfig QUIET)
    if(PkgConfig_FOUND)
        pkg_check_modules(PC_YAML QUIET yaml-0.1)
    endif()
    find_path(PTFKIT_LIBYAML_INCLUDE_DIR yaml.h HINTS ${PC_YAML_INCLUDEDIR})
    find_library(PTFKIT_LIBYAML_LIBRARY NAMES yaml yaml-0 libyaml HINTS ${PC_YAML_LIBDIR})
    if(PTFKIT_LIBYAML_INCLUDE_DIR AND PTFKIT_LIBYAML_LIBRARY)
        message(STATUS "Native tests use system libyaml: ${PTFKIT_LIBYAML_LIBRARY}")
        # Keep the pinned Clang sysroot ahead of the host's libc headers.
        if(PTFKIT_LIBYAML_INCLUDE_DIR STREQUAL "/usr/include" AND CMAKE_C_COMPILER_ID STREQUAL "Clang")
            target_compile_options(${target} PRIVATE -idirafter "${PTFKIT_LIBYAML_INCLUDE_DIR}")
        else()
            target_include_directories(${target} PRIVATE "${PTFKIT_LIBYAML_INCLUDE_DIR}")
        endif()
        target_link_libraries(${target} PRIVATE "${PTFKIT_LIBYAML_LIBRARY}")
        return()
    endif()

    message(STATUS "Native tests use libyaml via FetchContent")
    include(FetchContent)
    # libyaml 0.2.5 declares CMake 3.0 and uses the parent project's option names.
    set(CMAKE_POLICY_VERSION_MINIMUM 3.10)
    set(CMAKE_POLICY_DEFAULT_CMP0077 NEW)
    set(BUILD_TESTING OFF)
    set(BUILD_SHARED_LIBS OFF)
    if(POLICY CMP0135)
        cmake_policy(SET CMP0135 NEW)
    endif()
    FetchContent_Declare(libyaml
        URL https://codeload.github.com/yaml/libyaml/tar.gz/refs/tags/0.2.5
        URL_HASH SHA256=fa240dbf262be053f3898006d502d514936c818e422afdcf33921c63bed9bf2e
    )
    FetchContent_MakeAvailable(libyaml)
    # Keep libyaml's install rules out of the SDK, including on CMake < 3.28.
    set_property(DIRECTORY "${libyaml_SOURCE_DIR}" PROPERTY EXCLUDE_FROM_ALL TRUE)
    target_link_libraries(${target} PRIVATE yaml)
endfunction()

add_library(ptfkit_verification_cases STATIC support/verification_cases.c)
target_compile_features(ptfkit_verification_cases PRIVATE c_std_11)
target_compile_definitions(ptfkit_verification_cases PRIVATE
    PTFKIT_VERIFICATION_CASES_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../../../specs/verification"
)
ptfkit_link_test_yaml(ptfkit_verification_cases)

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
