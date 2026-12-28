# C++ client assets

- `cpp_logo.png`: the C++ logo, the title bar's mark, unaltered apart from scaling to 57x64.
  From [isocpp/logos](https://github.com/isocpp/logos) (`cpp_logo.png`), created by Jeremy Kratz.
  The logo is a trademark of the Standard C++ Foundation. Its
  [terms of use](https://isocpp.org/home/terms-of-use) allow the unaltered logo on materials related to
  standard C++, without implying the Foundation endorses them.
- `src/ui/cpp_logo_png.hpp` holds the same bytes for the build; regenerate it with
  `python3 scripts/embed_png.py assets/cpp_logo.png src/ui/cpp_logo_png.hpp kCppLogoPng` after changing the PNG.
