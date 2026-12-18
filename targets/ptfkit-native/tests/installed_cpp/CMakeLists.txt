cmake_minimum_required(VERSION 3.28)
project(ptfkit_installed_cpp_test LANGUAGES CXX)

find_package(ptfkit CONFIG REQUIRED COMPONENTS cpp)

add_executable(rosetta ../cpp/zhang_schaap2017.cpp)
target_include_directories(rosetta PRIVATE ..)
target_link_libraries(rosetta PRIVATE ptfkit::cpp)

enable_testing()
add_test(NAME rosetta COMMAND rosetta)

add_executable(qrf_prepared ../cpp/qrf_prepared_euptf2.cpp)
target_include_directories(qrf_prepared PRIVATE ..)
target_link_libraries(qrf_prepared PRIVATE ptfkit::cpp)
add_test(NAME qrf_prepared COMMAND qrf_prepared)
set_tests_properties(qrf_prepared PROPERTIES LABELS qrf)
