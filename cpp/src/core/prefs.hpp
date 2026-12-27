// Client-side view preferences (custom card order, sort mode, density),
// stored as JSON in the daemon's data folder.
#pragma once

#include <filesystem>
#include <string>
#include <vector>

namespace lq {

struct UiPrefs {
    std::vector<std::string> custom_order;
    std::string sort_mode = "alpha";
    bool compact = false;

    bool operator==(const UiPrefs&) const = default;
};

inline constexpr const char* kPrefsFileName = "native-imgui-ui.json";

// A missing or unreadable file gives the defaults; "custom" with no saved
// order falls back to "alpha".
UiPrefs load_prefs(const std::filesystem::path& path);
// Atomic write (temp file, then rename). Throws std::filesystem::filesystem_error.
void save_prefs(const std::filesystem::path& path, const UiPrefs& prefs);

}  // namespace lq
