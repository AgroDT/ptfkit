cmake_minimum_required(VERSION 3.28)
project(ptfkit_installed_cpp_test LANGUAGES CXX)

find_package(ptfkit CONFIG REQUIRED COMPONENTS cpp)

add_executable(rosetta ../cpp/zhang_schaap2017.cpp)
target_include_directories(rosetta PRIVATE ..)
target_link_libraries(rosetta PRIVATE ptfkit::cpp)

enable_testing()
add_test(NAME rosetta COMMAND rosetta)
