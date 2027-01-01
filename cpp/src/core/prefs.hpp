// Client-side view preferences (custom card order, sort mode, layout, theme),
// stored as JSON in the daemon's data folder.
#pragma once

#include <cstdint>
#include <filesystem>
#include <map>
#include <optional>
#include <string>
#include <vector>

namespace lq {

// A remote llmquota server, added from its link. Holds only that server's
// own access key, never a provider key.
struct Server {
    std::string id;
    std::string alias;
    std::string url;   // http://host:port
    std::string key;
    std::optional<std::string> fp;  // an https:// server's certificate fingerprint
    std::string role;  // "read" or "admin", as the server last said
    std::vector<std::string> custom_order;
    std::vector<std::string> alerts_seen;
    std::string added_at;

    std::string link() const { return url + "/#key=" + key + (fp ? "&fp=" + *fp : std::string()); }
    bool operator==(const Server&) const = default;
};

struct UiPrefs {
    std::vector<std::string> custom_order;
    std::string sort_mode = "alpha";
    bool sort_reversed = false;    // reverse the active sort order (unavailable stays at bottom)
    std::string layout = "list";   // "list" (the compact list) or "cards" (the grid of narrow cards)
    std::string theme = "system";  // "system", "light" or "dark"
    bool hide_unavailable = false;  // leave cards with no usable window out
    std::string card_style = "bars";  // the full cards: "bars" or "dials"
    std::string on_top = "list";    // float above other windows: "list" (in the small list), "always" or "off"
    // Window sizes in points, 0 = the default: the small list's width (its
    // height follows the list), and the full cards' width and height.
    float list_width = 0.0f, cards_width = 0.0f, cards_height = 0.0f;
    // The window's top-left corner in screen pixels when the app last closed;
    // none puts it where the system likes.
    std::optional<std::pair<int, int>> window_pos;
    // The graph range is how this window looks, so it is kept here, not on
    // the server. Until it is first changed here (views_local false) the
    // server's old values show; the first change copies them in.
    bool views_local = false;
    std::int64_t view_seconds = 0;
    std::map<std::string, std::int64_t> card_views;
    // Remote servers in list order. This computer's server is not listed: it
    // is always first, keeps custom_order above and needs no key.
    std::vector<Server> servers;
    std::string active_server;  // a Server::id, or "" for this computer
    std::string local_alias;    // "" means "This computer"
    std::vector<std::string> alerts_seen;  // this computer's, only active ones

    const Server* active() const;
    Server* active();
    std::string local_name() const { return local_alias.empty() ? "This computer" : local_alias; }
    std::string active_alias() const { return active() ? active()->alias : local_name(); }
    const std::vector<std::string>& order() const { return active() ? active()->custom_order : custom_order; }
    void set_order(std::vector<std::string> order);
    // The new alerts among `ids`; only the active ones are remembered.
    std::vector<std::string> take_new_alerts(const std::vector<std::string>& ids);

    // Show this window's graph ranges in the server's settings.
    template <class Settings>
    void apply_views(Settings& s) const {
        if (!views_local) return;
        s.view_seconds = view_seconds;
        s.card_views.clear();
        for (const auto& [k, v] : card_views) s.card_views[k] = v;
    }
    // Set the graph range here: one card's (nullopt = back to this window's
    // default) or, with no card, the default. `server` gives the values to
    // start from the first time.
    template <class Settings>
    void set_view(const Settings& server, const std::optional<std::string>& card, std::optional<std::int64_t> seconds) {
        if (!views_local) {
            views_local = true;
            view_seconds = server.view_seconds;
            card_views.clear();
            for (const auto& [k, v] : server.card_views)
                if (v) card_views[k] = *v;
        }
        if (card) {
            if (seconds) card_views[*card] = *seconds;
            else card_views.erase(*card);
        } else if (seconds) {
            view_seconds = *seconds;
        }
    }

    bool list_layout() const { return layout != "cards"; }
    bool dials() const { return card_style == "dials"; }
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
