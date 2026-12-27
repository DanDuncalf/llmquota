// DejaVu fonts compressed into the executable at build time (cmake/Gui.cmake).
#pragma once

namespace lq::ui::embedded {

struct Blob {
    const void* data;
    int size;
};

Blob dejavu_sans();
Blob dejavu_sans_bold();
Blob dejavu_mono();
Blob dejavu_mono_bold();

}  // namespace lq::ui::embedded
