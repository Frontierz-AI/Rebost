# whisper.cpp is compiled from here instead of its own CMakeLists.txt, which
# also builds Parakeet and the Neural Engine loader left out in shim.cpp.
cmake_minimum_required(VERSION 3.14)
project(rebost-whisper C CXX)

if(MSVC)
  add_compile_options(/utf-8)
  add_compile_definitions(_CRT_SECURE_NO_WARNINGS)
endif()

add_subdirectory(whisper.cpp/ggml)

find_package(Threads REQUIRED)
file(STRINGS whisper.cpp/VERSION version)
add_library(whisper STATIC whisper.cpp/src/whisper.cpp src/shim.cpp)
target_include_directories(whisper PRIVATE whisper.cpp/include whisper.cpp/src)
target_compile_features(whisper PRIVATE cxx_std_11)
target_compile_definitions(whisper PRIVATE WHISPER_VERSION="${version}")
target_link_libraries(whisper PRIVATE ggml Threads::Threads)
install(TARGETS whisper ARCHIVE DESTINATION lib)
