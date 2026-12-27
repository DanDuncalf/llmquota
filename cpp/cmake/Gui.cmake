# GUI dependencies: GLFW, Dear ImGui (GLFW + OpenGL 3 backends, ImGui's own
# GL loader) and the DejaVu fonts, embedded into the executable.
find_package(OpenGL REQUIRED)

FetchContent_Declare(glfw
  URL https://github.com/glfw/glfw/releases/download/3.5.1/glfw-3.5.1.zip
  URL_HASH SHA256=ea79bc5feffc254c87291980c2d0bce9acebb68c4983b79f961dcd2cb8a611a0
  DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
set(GLFW_BUILD_DOCS OFF CACHE INTERNAL "")
set(GLFW_BUILD_TESTS OFF CACHE INTERNAL "")
set(GLFW_BUILD_EXAMPLES OFF CACHE INTERNAL "")
set(GLFW_INSTALL OFF CACHE INTERNAL "")
# X11 only on Linux (Wayland sessions run it through XWayland), which keeps
# the build to the usual X11 development packages.
set(GLFW_BUILD_WAYLAND OFF CACHE INTERNAL "")

FetchContent_Declare(imgui
  URL https://github.com/ocornut/imgui/archive/refs/tags/v1.93.1.tar.gz
  URL_HASH SHA256=ab054563b427b32d3096a1bd975813d355aaabecfeb537f13cfda9d1dedfe2af
  DOWNLOAD_EXTRACT_TIMESTAMP TRUE)

FetchContent_Declare(dejavu
  URL https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.tar.bz2
  URL_HASH SHA256=fa9ca4d13871dd122f61258a80d01751d603b4d3ee14095d65453b4e846e17d7
  DOWNLOAD_EXTRACT_TIMESTAMP TRUE)

FetchContent_MakeAvailable(glfw imgui dejavu)

add_library(lq_imgui STATIC
  ${imgui_SOURCE_DIR}/imgui.cpp
  ${imgui_SOURCE_DIR}/imgui_draw.cpp
  ${imgui_SOURCE_DIR}/imgui_tables.cpp
  ${imgui_SOURCE_DIR}/imgui_widgets.cpp
  ${imgui_SOURCE_DIR}/misc/cpp/imgui_stdlib.cpp
  ${imgui_SOURCE_DIR}/backends/imgui_impl_glfw.cpp
  ${imgui_SOURCE_DIR}/backends/imgui_impl_opengl3.cpp)
target_include_directories(lq_imgui SYSTEM PUBLIC ${imgui_SOURCE_DIR} ${imgui_SOURCE_DIR}/backends ${imgui_SOURCE_DIR}/misc/cpp)
target_compile_definitions(lq_imgui PUBLIC IMGUI_DISABLE_OBSOLETE_FUNCTIONS IMGUI_DEFINE_MATH_OPERATORS GL_SILENCE_DEPRECATION)
target_link_libraries(lq_imgui PUBLIC glfw OpenGL::GL ${CMAKE_DL_LIBS})

# Fonts: compress each TTF with ImGui's own tool into a C array at build time.
add_executable(lq_binary_to_compressed_c ${imgui_SOURCE_DIR}/misc/fonts/binary_to_compressed_c.cpp)
set(LQ_FONT_DIR "${CMAKE_CURRENT_BINARY_DIR}/fonts")
file(MAKE_DIRECTORY "${LQ_FONT_DIR}")  # Make, unlike Ninja, does not create output folders
set(LQ_FONT_INLS)
foreach(font IN ITEMS "DejaVuSans:dejavu_sans" "DejaVuSans-Bold:dejavu_sans_bold"
                      "DejaVuSansMono:dejavu_mono" "DejaVuSansMono-Bold:dejavu_mono_bold")
  string(REPLACE ":" ";" parts "${font}")
  list(GET parts 0 file)
  list(GET parts 1 symbol)
  set(ttf "${dejavu_SOURCE_DIR}/ttf/${file}.ttf")
  set(inl "${LQ_FONT_DIR}/${symbol}.inl")
  add_custom_command(OUTPUT "${inl}"
    COMMAND ${CMAKE_COMMAND} -DTOOL=$<TARGET_FILE:lq_binary_to_compressed_c>
            -DINPUT=${ttf} -DSYMBOL=${symbol} -DOUTPUT=${inl}
            -P ${CMAKE_CURRENT_SOURCE_DIR}/cmake/EmbedFont.cmake
    DEPENDS lq_binary_to_compressed_c "${ttf}" ${CMAKE_CURRENT_SOURCE_DIR}/cmake/EmbedFont.cmake
    COMMENT "Embedding ${file}.ttf"
    VERBATIM)
  list(APPEND LQ_FONT_INLS "${inl}")
endforeach()
set(LQ_FONT_SOURCES ${CMAKE_CURRENT_SOURCE_DIR}/src/ui/embedded_fonts.cpp)
set_source_files_properties(${LQ_FONT_SOURCES} PROPERTIES
  OBJECT_DEPENDS "${LQ_FONT_INLS}"
  INCLUDE_DIRECTORIES "${LQ_FONT_DIR}")
add_custom_target(lq_fonts DEPENDS ${LQ_FONT_INLS})
