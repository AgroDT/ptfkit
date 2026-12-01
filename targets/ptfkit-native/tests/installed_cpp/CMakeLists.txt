cmake_minimum_required(VERSION 3.28)
project(ptfkit_installed_cpp_test LANGUAGES CXX)

find_package(ptfkit CONFIG REQUIRED COMPONENTS cpp)

add_executable(rosetta ../cpp/zhang_schaap2017.cpp)
target_include_directories(rosetta PRIVATE ..)
target_link_libraries(rosetta PRIVATE ptfkit::cpp)

enable_testing()
add_test(NAME rosetta COMMAND rosetta)

add_executable(qrf ../cpp/qrf_szabo_weynants_weber2021.cpp)
target_include_directories(qrf PRIVATE ..)
target_link_libraries(qrf PRIVATE ptfkit::cpp)
add_test(NAME qrf COMMAND qrf)
set_tests_properties(qrf PROPERTIES SKIP_RETURN_CODE 77 LABELS qrf)
