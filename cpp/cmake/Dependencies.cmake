# Non-GUI dependencies: JSON, HTTP and the test framework.
include(FetchContent)
find_package(Threads REQUIRED)

FetchContent_Declare(nlohmann_json
  URL https://github.com/nlohmann/json/releases/download/v3.12.0/json.tar.xz
  URL_HASH SHA256=42f6e95cad6ec532fd372391373363b62a14af6d771056dbfc86160e6dfff7aa
  DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
set(JSON_BuildTests OFF CACHE INTERNAL "")
set(JSON_Install OFF CACHE INTERNAL "")

# cpp-httplib as its single header: its own CMake project would look for
# OpenSSL, zlib and brotli, and the client only speaks plain HTTP on loopback.
FetchContent_Declare(httplib
  URL https://raw.githubusercontent.com/yhirose/cpp-httplib/v0.39.0/httplib.h
  URL_HASH SHA256=3db7d90657bf6346ca5b4e153ecbd0b2eef603dcd407cdeb483e683ecec7031f
  DOWNLOAD_NO_EXTRACT TRUE)

FetchContent_Declare(doctest
  URL https://raw.githubusercontent.com/doctest/doctest/v2.5.3/doctest/doctest.h
  URL_HASH SHA256=cfd518a3ef90f67e1f3ba514df23fb3627437de1a2feeba78cf5062a40021421
  DOWNLOAD_NO_EXTRACT TRUE)

# stb_image for the provider logos the daemon serves as PNG (PNG only).
FetchContent_Declare(stb_image
  URL https://raw.githubusercontent.com/nothings/stb/21866938dc8288aec83f31bb02e655a0d3847cd7/stb_image.h
  URL_HASH SHA256=dfc2aadda6295f67f677587773f25e5bf8c8ad427ed0db7c518525c91e72e020
  DOWNLOAD_NO_EXTRACT TRUE)

FetchContent_MakeAvailable(nlohmann_json httplib doctest stb_image)

add_library(lq_httplib INTERFACE)
target_include_directories(lq_httplib SYSTEM INTERFACE "${httplib_SOURCE_DIR}")
if(WIN32)
  target_compile_definitions(lq_httplib INTERFACE _WIN32_WINNT=0x0A00 NOMINMAX WIN32_LEAN_AND_MEAN)
  target_link_libraries(lq_httplib INTERFACE ws2_32)
endif()

add_library(lq_stb INTERFACE)
target_include_directories(lq_stb SYSTEM INTERFACE "${stb_image_SOURCE_DIR}")

add_library(lq_doctest INTERFACE)
target_include_directories(lq_doctest SYSTEM INTERFACE "${doctest_SOURCE_DIR}")
