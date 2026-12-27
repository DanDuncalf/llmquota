// The dashboard's state between frames: the latest snapshot, sorted cards,
// status line, notices, writes in flight and the saved view preferences.
// Drawing code reads it and calls its methods; it never blocks.
#pragma once

#include <chrono>
#include <filesystem>
#include <memory>
#include <optional>
#include <set>
#include <string>
#include <vector>

#include "core/client.hpp"
#include "core/prefs.hpp"

namespace lq {

enum class View { Dashboard, Cards };

class Controller {
public:
    Controller(WorkerLink link, std::optional<std::filesystem::path> prefs_path);

    // Queue a command. Refuses a second write for the same card, or a second
    // settings write, until the first one reports back.
    bool send(Command c);
    void drain_events();

    void set_sort_mode(SortMode mode);
    void toggle_layout();
    void set_theme(std::string theme);
    void set_on_top(std::string on_top);
    // Remember the window sizes (points); saved when they change.
    void set_window_sizes(float list_width, float cards_width, float cards_height);
    void set_hide_unavailable(bool hide);
    // Drop `source` card onto `target`: switches to the custom order.
    void move_card(const std::string& source, const std::string& target);
    void rebuild_groups();

    const UiPrefs& prefs() const { return prefs_; }
    SortMode sort_mode() const { return sort_mode_from(prefs_.sort_mode); }
    const DashboardResponse* snapshot() const { return snapshot_.get(); }
    const std::vector<CardGroup>& groups() const { return groups_; }
    const std::string& status_text() const { return status_text_; }
    bool ready() const { return ready_; }
    bool refreshing() const { return refreshing_; }
    bool settings_pending() const { return settings_pending_; }
    bool card_busy(const std::string& id) const { return inflight_.contains(id); }
    std::optional<std::int64_t> seconds_since_fetch() const;
    const std::string& notice() const { return notice_; }
    void dismiss_notice() { notice_.clear(); }

    View view = View::Dashboard;
    std::string card_filter;
    std::set<std::string> catalog_open;  // card keys whose full model list is expanded

private:
    void save();

    WorkerLink link_;
    std::optional<std::filesystem::path> prefs_path_;
    UiPrefs prefs_;
    std::shared_ptr<const DashboardResponse> snapshot_;
    std::vector<CardGroup> groups_;
    std::string status_text_ = "Connecting to LLMQuota API on 127.0.0.1 ...";
    bool ready_ = false;
    bool refreshing_ = false;
    bool settings_pending_ = false;
    std::optional<std::chrono::steady_clock::time_point> last_fetch_;
    std::string notice_;
    std::set<std::string> inflight_;
};

}  // namespace lq
