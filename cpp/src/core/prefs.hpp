// Client-side view preferences (custom card order, sort mode, layout, theme),
// stored as JSON in the daemon's data folder.
#pragma once

#include <filesystem>
#include <string>
#include <vector>

namespace lq {

struct UiPrefs {
    std::vector<std::string> custom_order;
    std::string sort_mode = "alpha";
    std::string layout = "list";   // "list" (the compact list) or "cards" (the grid of narrow cards)
    std::string theme = "system";  // "system", "light" or "dark"
    bool hide_unavailable = false;  // leave cards with no usable window out
    std::string on_top = "list";    // float above other windows: "list" (in the small list), "always" or "off"
    // Window sizes in points, 0 = the default: the small list's width (its
    // height follows the list), and the full cards' width and height.
    float list_width = 0.0f, cards_width = 0.0f, cards_height = 0.0f;

    bool list_layout() const { return layout != "cards"; }
    bool on_top_now() const { return on_top == "always" || (on_top == "list" && list_layout()); }

    bool operator==(const UiPrefs&) const = default;
};

inline constexpr const char* kPrefsFileName = "native-imgui-ui.json";

// A missing or unreadable file gives the defaults; "custom" with no saved
// order falls back to "alpha"; unknown layout/theme values (and the old
// `compact` flag) give the defaults.
UiPrefs load_prefs(const std::filesystem::path& path);
// Atomic write (temp file, then rename). Throws std::filesystem::filesystem_error.
void save_prefs(const std::filesystem::path& path, const UiPrefs& prefs);

}  // namespace lq
