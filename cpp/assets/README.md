# C++ client assets

- `cpp-icon-32.png`, `cpp-icon-128.png`: the window's icon (title bar and taskbar): the C++ logo,
  unaltered apart from scaling and centring on a transparent square. From
  [isocpp/logos](https://github.com/isocpp/logos) (`cpp_logo.png`), created by Jeremy Kratz.
  The logo is a trademark of the Standard C++ Foundation. Its
  [terms of use](https://isocpp.org/home/terms-of-use) allow the unaltered logo on materials related to
  standard C++, without implying the Foundation endorses them.
- `cpp-icon.ico`: multi-size Windows executable and window icon (16, 24, 32, 48, 64 as 32-bit BGRA DIB;
  128, 256 as PNG), embedded via `src/llmquota-imgui.rc` (`GLFW_ICON`) for File Explorer, taskbar, and title bar.
  Regenerate from the PNGs with:
  `py scripts/make-ico.py cpp/assets/cpp-icon.ico cpp/assets/cpp-icon-128.png --size32 cpp/assets/cpp-icon-32.png`.
- `src/window_icon_png.hpp` holds the same bytes for the build. After changing a PNG, run
  `python3 scripts/embed_png.py src/window_icon_png.hpp kCppIcon32=assets/cpp-icon-32.png kCppIcon128=assets/cpp-icon-128.png`.
