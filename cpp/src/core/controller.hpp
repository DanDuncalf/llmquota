// The dashboard's state between frames: the latest snapshot, sorted cards,
// status line, notices, writes in flight and the saved view preferences.
// Drawing code reads it and calls its methods; it never blocks.
#pragma once

#include <chrono>
#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <set>
#include <string>
#include <vector>

#include "core/client.hpp"
#include "core/prefs.hpp"

namespace lq {

enum class View { Dashboard, Cards };

// One row of the server list: this computer (id "") and each added server.
struct ServerRow {
    std::string id;
    std::string alias;
    std::string address;
    std::string badge;  // "Admin", "Read-only" or ""
    bool active = false;
    enum class State { Idle, Connecting, Connected, KeyProblem } state = State::Idle;
};

// The server the prefs put on screen, when it is a remote one (from its link).
std::optional<cmd::SetTarget> remote_target(const UiPrefs& prefs);

class Controller {
public:
    Controller(WorkerLink link, std::optional<std::filesystem::path> prefs_path);

    // Queue a command. Refuses a second write for the same card, or a second
    // settings write, until the first one reports back.
    bool send(Command c);
    void drain_events();

    void set_sort_mode(SortMode mode);
    void toggle_sort_reversed();
    void toggle_layout();
    void set_theme(std::string theme);
    void set_on_top(std::string on_top);
    // Remember the window sizes (points); saved when they change.
    void set_window_sizes(float list_width, float cards_width, float cards_height);
    void set_hide_unavailable(bool hide);
    void set_card_style(std::string style);  // "bars" or "dials"
    // This window's graph range (kept in its prefs, never on the server):
    // one card's (nullopt seconds = this window's default), or the default.
    void set_graph_view(const std::optional<std::string>& card, std::optional<std::int64_t> seconds);
    void set_window_pos(int x, int y);
    // Drop `source` card onto `target`: switches to the custom order.
    void move_card(const std::string& source, const std::string& target);
    void rebuild_groups();

    const UiPrefs& prefs() const { return prefs_; }
    SortMode sort_mode() const { return sort_mode_from(prefs_.sort_mode); }
    bool sort_reversed() const { return prefs_.sort_reversed; }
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
    void set_notice(std::string n) { notice_ = std::move(n); }

    // Several servers. `local_base` is this computer's API; `has_local` is
    // false on a client-only install (no llmquotad beside the client).
    void init_servers(BaseUrl local_base, bool has_local);
    void switch_server(const std::string& id);  // "" for this computer
    void save_server(Server s);                 // add or replace, then show it
    void remove_server(const std::string& id);
    std::vector<ServerRow> server_rows() const;
    bool has_local() const { return has_local_; }
    // The server on screen: its API and, for a remote one, its key.
    const BaseUrl& target_base() const { return target_.base; }
    const std::optional<std::string>& target_key() const { return target_.key; }
    bool read_only() const { return role_ == "read"; }
    const std::optional<std::string>& role() const { return role_; }
    // The version the server reports, if it says.
    const std::optional<std::string>& server_version() const { return server_version_; }
    const std::optional<std::string>& remote_problem() const { return remote_problem_; }
    // This machine's remote access settings, asked for once while it is on screen.
    const Json* access();
    // Local provider discovery (owner-only).
    const DiscoverResponse* discover();
    bool discovering() const { return discovering_; }
    bool picker_busy() const { return picker_busy_; }
    const std::optional<std::string>& picker_error() const { return picker_error_; }
    bool onboarding_prompt = false;
    void rediscover();
    void select_cards(std::vector<std::string> shown, bool dismiss_only);
    void clear_picker_error() { picker_error_.reset(); }
    void set_lan(bool on) { link_.commands->push(cmd::SetLan{on}); }
    void set_tls(bool on) { link_.commands->push(cmd::SetTls{on}); }
    void reset_key(std::string role) { link_.commands->push(cmd::ResetKey{std::move(role)}); }
    void retry() { link_.commands->push(cmd::RetryService{}); }
    // The port dialog: {wanted port, port in use now} while it should show.
    const std::optional<std::pair<std::uint16_t, std::uint16_t>>& port_prompt() const { return port_prompt_; }
    void set_port(std::uint16_t port) {
        port_prompt_.reset();
        link_.commands->push(cmd::SetPort{port});
    }
    // Shows new alerts; unset in tests.
    std::function<void(const std::string&)> notifier;

    View view = View::Dashboard;
    std::string card_filter;
    std::set<std::string> catalog_open;  // card keys whose full model list is expanded

private:
    void save();
    void retarget();
    void notify_alerts();

    WorkerLink link_;
    std::optional<std::filesystem::path> prefs_path_;
    UiPrefs prefs_;
    std::shared_ptr<const DashboardResponse> snapshot_;
    // The server's own settings from the last snapshot, before this window's
    // graph ranges are laid over them.
    std::optional<PulseSettings> server_pulse_;
    void overlay_views();
    std::vector<CardGroup> groups_;
    std::string status_text_ = "Connecting to LLMQuota API on 127.0.0.1 ...";
    bool ready_ = false;
    bool refreshing_ = false;
    bool settings_pending_ = false;
    std::optional<std::chrono::steady_clock::time_point> last_fetch_;
    std::string notice_;
    std::set<std::string> inflight_;
    BaseUrl local_base_{"http://127.0.0.1:8787", "127.0.0.1", 8787, false, std::nullopt};
    bool has_local_ = true;
    cmd::SetTarget target_{local_base_, std::nullopt};
    std::optional<std::string> role_;
    std::optional<std::string> server_version_;
    std::optional<std::string> remote_problem_;
    std::optional<Json> access_;
    bool access_asked_ = false;
    std::optional<DiscoverResponse> discover_;
    bool discover_asked_ = false;
    bool discovering_ = false;
    bool picker_busy_ = false;
    std::optional<std::string> picker_error_;
    std::optional<std::pair<std::uint16_t, std::uint16_t>> port_prompt_;
};

}  // namespace lq
