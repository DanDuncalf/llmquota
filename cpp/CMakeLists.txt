# llmquota-imgui: the native Dear ImGui client for the llmquotad API.
# Every dependency is fetched at configure time from a pinned URL and checked
# against its SHA-256, so a build needs only CMake, a C++20 compiler and the
# platform's OpenGL/X11 development files.
cmake_minimum_required(VERSION 3.24...4.2)

# The repository's package.json is the single version source.
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/../package.json" LQ_PACKAGE_JSON)
string(JSON LQ_VERSION GET "${LQ_PACKAGE_JSON}" version)

project(llmquota_imgui VERSION ${LQ_VERSION} LANGUAGES C CXX)

option(LLMQUOTA_IMGUI_APP "Build the llmquota-imgui executable (needs OpenGL)" ON)
option(LLMQUOTA_IMGUI_TESTS "Build the unit tests" ON)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
if(APPLE AND NOT CMAKE_OSX_DEPLOYMENT_TARGET)
  # std::format of floating point needs macOS 13.3 in libc++.
  set(CMAKE_OSX_DEPLOYMENT_TARGET "13.3" CACHE STRING "" FORCE)
endif()
if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
  set(CMAKE_BUILD_TYPE Release CACHE STRING "" FORCE)
endif()

include(cmake/Dependencies.cmake)

# ---------------------------------------------------------------------------
# llmquota_core: everything that does not draw. The tests link only this.
add_library(llmquota_core STATIC
  src/core/model.cpp
  src/core/dates.cpp
  src/core/pulse.cpp
  src/core/prefs.cpp
  src/core/service.cpp
  src/core/process.cpp
  src/core/client.cpp
  src/core/settings.cpp
  src/core/layout.cpp
  src/core/logo.cpp
  src/core/controller.cpp
  src/core/compact.cpp
  src/core/logos.cpp
  src/core/link.cpp
  src/core/servers.cpp
  src/core/notify.cpp
  src/core/https.cpp
)
target_include_directories(llmquota_core PUBLIC src)
target_compile_definitions(llmquota_core PUBLIC LLMQUOTA_VERSION="${LQ_VERSION}")
target_link_libraries(llmquota_core PUBLIC nlohmann_json::nlohmann_json lq_httplib Threads::Threads PRIVATE lq_stb)
# https:// server links, pinned to the certificate fingerprint in the link.
# Off by default: Windows ships no OpenSSL, and the client would need its DLLs.
option(LLMQUOTA_HTTPS "Open https:// server links (needs OpenSSL 3)" OFF)
if(LLMQUOTA_HTTPS)
  find_package(OpenSSL 3 REQUIRED)
  target_compile_definitions(llmquota_core PUBLIC CPPHTTPLIB_OPENSSL_SUPPORT)
  target_link_libraries(llmquota_core PUBLIC OpenSSL::SSL OpenSSL::Crypto)
endif()
if(MSVC)
  target_compile_options(llmquota_core PUBLIC /W4 /utf-8 /permissive- /Zc:__cplusplus)
  target_compile_definitions(llmquota_core PUBLIC _CRT_SECURE_NO_WARNINGS)  # std::getenv is fine here
else()
  target_compile_options(llmquota_core PRIVATE -Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wno-sign-conversion)
endif()

# ---------------------------------------------------------------------------
if(LLMQUOTA_IMGUI_APP)
  include(cmake/Gui.cmake)

  add_executable(llmquota-imgui WIN32
    src/main.cpp
    src/ui/theme.cpp
    src/ui/fonts.cpp
    src/ui/widgets.cpp
    src/ui/menus.cpp
    src/ui/pulse_widget.cpp
    src/ui/card.cpp
    src/ui/app.cpp
    src/ui/servers_ui.cpp
    ${LQ_FONT_SOURCES}
  )
  target_link_libraries(llmquota-imgui PRIVATE llmquota_core lq_imgui)
  if(WIN32)
    target_link_libraries(llmquota-imgui PRIVATE advapi32)  # RegGetValueW for the System theme
    target_sources(llmquota-imgui PRIVATE src/llmquota-imgui.rc)
    target_include_directories(llmquota-imgui PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/assets")
    set_source_files_properties(src/llmquota-imgui.rc PROPERTIES OBJECT_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/assets/cpp-icon.ico")
  endif()
  if(NOT MSVC)
    target_compile_options(llmquota-imgui PRIVATE -Wall -Wextra -Wshadow)
  endif()
  if(MSVC)
    # A GUI-subsystem program with an ordinary main().
    target_link_options(llmquota-imgui PRIVATE /ENTRY:mainCRTStartup)
    target_sources(llmquota-imgui PRIVATE src/llmquota-imgui.manifest)  # per-monitor v2 DPI
  endif()
endif()

# ---------------------------------------------------------------------------
if(LLMQUOTA_IMGUI_TESTS)
  enable_testing()
  add_executable(llmquota-imgui-tests
    tests/main.cpp
    tests/test_model.cpp
    tests/test_dates.cpp
    tests/test_pulse.cpp
    tests/test_prefs.cpp
    tests/test_service.cpp
    tests/test_client.cpp
    tests/test_settings.cpp
    tests/test_layout.cpp
    tests/test_logo.cpp
    tests/test_controller.cpp
    tests/test_compact.cpp
    tests/test_logos.cpp
    tests/test_link.cpp
  )
  target_link_libraries(llmquota-imgui-tests PRIVATE llmquota_core lq_doctest)
  # The link table shared with the Rust parser.
  target_compile_definitions(llmquota-imgui-tests PRIVATE LQ_VECTORS_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../rust/vectors")
  add_test(NAME unit COMMAND llmquota-imgui-tests)
endif()

if(LLMQUOTA_IMGUI_APP AND LLMQUOTA_IMGUI_TESTS)
  add_executable(llmquota-imgui-ui-tests
    tests/main.cpp
    tests/test_menus.cpp
    src/ui/theme.cpp
    src/ui/fonts.cpp
    src/ui/widgets.cpp
    src/ui/menus.cpp
    ${LQ_FONT_SOURCES}
  )
  target_link_libraries(llmquota-imgui-ui-tests PRIVATE llmquota_core lq_imgui lq_doctest)
  if(WIN32)
    target_link_libraries(llmquota-imgui-ui-tests PRIVATE advapi32)
  endif()
  add_test(NAME ui COMMAND llmquota-imgui-ui-tests)
endif()
