#include "core/controller.hpp"

#include <cmath>
#include <algorithm>

#include "core/compact.hpp"
#include "core/link.hpp"

namespace lq {

Controller::Controller(WorkerLink link, std::optional<std::filesystem::path> prefs_path)
    : link_(std::move(link)), prefs_path_(std::move(prefs_path)) {
    if (prefs_path_) prefs_ = load_prefs(*prefs_path_);
}

bool Controller::send(Command c) {
    const bool write = std::holds_alternative<cmd::RefreshCard>(c) || std::holds_alternative<cmd::SetCardShown>(c) ||
                       std::holds_alternative<cmd::PutSettings>(c);
    if (write && read_only()) {
        notice_ = "Read-only link: change this on " + prefs_.active_alias() + ", or add its admin link";
        return false;
    }
    std::optional<std::string> track;
    if (auto* r = std::get_if<cmd::RefreshCard>(&c)) track = r->card_id;
    if (auto* s = std::get_if<cmd::SetCardShown>(&c)) track = s->card_id;
    const bool is_settings = std::holds_alternative<cmd::PutSettings>(c);
    const bool is_fetch = std::holds_alternative<cmd::FetchNow>(c);
    if (track && inflight_.contains(*track)) return false;
    if (is_settings && settings_pending_) return false;
    if (!link_.commands->push(std::move(c))) return false;
    if (track)
        inflight_.insert(*track);
    else if (is_settings)
        settings_pending_ = true;
    else if (is_fetch)
        refreshing_ = true;
    return true;
}

void Controller::drain_events() {
    for (WorkerEvent& e : link_.events->drain()) {
        if (auto* s = std::get_if<ev::Status>(&e)) {
            status_text_ = std::move(s->text);
            ready_ = s->ready;
            if (!ready_) refreshing_ = false;
        } else if (auto* snap = std::get_if<ev::Snapshot>(&e)) {
            snapshot_ = std::move(snap->data);
            server_pulse_.reset();
            if (snapshot_ && snapshot_->pulse_settings) server_pulse_ = snapshot_->pulse_settings->settings;
            overlay_views();
            ready_ = true;
            refreshing_ = false;
            remote_problem_.reset();
            if (!access_) access_asked_ = false;  // ask again now that the daemon answers
            if (!discover_ && !prefs_.active() && has_local_) discover_asked_ = false;
            last_fetch_ = std::chrono::steady_clock::now();
            rebuild_groups();
            notify_alerts();
        } else if (auto* rem = std::get_if<ev::Remote>(&e)) {
            remote_problem_ = rem->problem;
            if (rem->role) {
                role_ = rem->role;
                if (Server* sv = prefs_.active(); sv && sv->role != *rem->role) {
                    sv->role = *rem->role;
                    save();
                }
            }
        } else if (auto* acc = std::get_if<ev::Access>(&e)) {
            access_ = std::move(acc->data);
        } else if (auto* disc = std::get_if<ev::Discover>(&e)) {
            discovering_ = false;
            if (disc->data) {
                const bool open = disc->data->needs_onboarding && !prefs_.active() && has_local_;
                discover_ = std::move(*disc->data);
                if (open) onboarding_prompt = true;
            } else if (disc->error) {
                picker_error_ = *disc->error;
            }
        } else if (auto* sel = std::get_if<ev::CardsSelected>(&e)) {
            picker_busy_ = false;
            if (sel->ok) {
                picker_error_.reset();
                if (!sel->message.empty()) notice_ = std::move(sel->message);
                if (!prefs_.active() && has_local_) rediscover();
            } else {
                picker_error_ = sel->message;
                notice_ = std::move(sel->message);
            }
        } else if (auto* lb = std::get_if<ev::LocalBase>(&e)) {
            local_base_ = std::move(lb->base);
            if (!prefs_.active()) target_ = cmd::SetTarget{local_base_, std::nullopt};
        } else if (auto* sv = std::get_if<ev::ServerVersion>(&e)) {
            server_version_ = std::move(sv->version);
        } else if (auto* pp = std::get_if<ev::PortPrompt>(&e)) {
            port_prompt_ = std::pair{pp->wanted, pp->port};
        } else if (auto* done = std::get_if<ev::ActionDone>(&e)) {
            if (done->card_id)
                inflight_.erase(*done->card_id);
            else
                settings_pending_ = false;
            notice_ = std::move(done->message);
        }
    }
}

void Controller::save() {
    if (!prefs_path_) return;
    try {
        save_prefs(*prefs_path_, prefs_);
    } catch (const std::exception& e) {
        notice_ = std::string("Could not save UI prefs: ") + e.what();
    }
}

void Controller::rebuild_groups() {
    if (!snapshot_) {
        groups_.clear();
        return;
    }
    groups_ = build_groups(snapshot_->cards, snapshot_->state.buckets);
    sort_groups(groups_, sort_mode(), prefs_.order(), snapshot_->cards, now_epoch());
    if (prefs_.sort_reversed) std::reverse(groups_.begin(), groups_.end());
    // Cards with no usable window sit at the bottom, or leave if asked.
    auto dead = std::stable_partition(groups_.begin(), groups_.end(), [](const CardGroup& g) { return !fully_unavailable(g); });
    if (prefs_.hide_unavailable) groups_.erase(dead, groups_.end());
}

void Controller::set_sort_mode(SortMode mode) {
    if (prefs_.sort_mode == sort_mode_str(mode)) return;
    prefs_.sort_mode = std::string(sort_mode_str(mode));
    save();
    rebuild_groups();
}

void Controller::toggle_sort_reversed() {
    prefs_.sort_reversed = !prefs_.sort_reversed;
    save();
    rebuild_groups();
}

void Controller::toggle_layout() {
    prefs_.layout = prefs_.list_layout() ? "cards" : "list";
    save();
}

void Controller::overlay_views() {
    if (!snapshot_ || !snapshot_->pulse_settings || !server_pulse_ || !prefs_.views_local) return;
    auto copy = std::make_shared<DashboardResponse>(*snapshot_);
    copy->pulse_settings->settings = *server_pulse_;
    prefs_.apply_views(copy->pulse_settings->settings);
    snapshot_ = std::move(copy);
}

void Controller::set_graph_view(const std::optional<std::string>& card, std::optional<std::int64_t> seconds) {
    prefs_.set_view(server_pulse_.value_or(PulseSettings{}), card, seconds);
    save();
    overlay_views();
}

void Controller::set_window_pos(int x, int y) {
    if (prefs_.window_pos == std::pair{x, y}) return;
    prefs_.window_pos = std::pair{x, y};
    save();
}

void Controller::set_card_style(std::string style) {
    if (prefs_.card_style == style) return;
    prefs_.card_style = std::move(style);
    save();
}

void Controller::set_theme(std::string theme) {
    if (prefs_.theme == theme) return;
    prefs_.theme = std::move(theme);
    save();
}

void Controller::set_on_top(std::string on_top) {
    if (prefs_.on_top == on_top) return;
    prefs_.on_top = std::move(on_top);
    save();
}

void Controller::set_window_sizes(float list_width, float cards_width, float cards_height) {
    auto r = [](float v) { return std::round(v); };
    if (r(list_width) == prefs_.list_width && r(cards_width) == prefs_.cards_width && r(cards_height) == prefs_.cards_height) return;
    prefs_.list_width = r(list_width);
    prefs_.cards_width = r(cards_width);
    prefs_.cards_height = r(cards_height);
    save();
}

void Controller::set_hide_unavailable(bool hide) {
    if (prefs_.hide_unavailable == hide) return;
    prefs_.hide_unavailable = hide;
    save();
    rebuild_groups();
}

void Controller::move_card(const std::string& source, const std::string& target) {
    std::vector<std::string> keys;
    for (const CardGroup& g : groups_) keys.push_back(g.key);
    auto next = move_key(keys, source, target);
    if (!next) return;
    prefs_.set_order(std::move(*next));
    prefs_.sort_mode = std::string(sort_mode_str(SortMode::Custom));
    prefs_.sort_reversed = false;
    save();
    rebuild_groups();
}

void Controller::init_servers(BaseUrl local_base, bool has_local) {
    local_base_ = std::move(local_base);
    target_ = cmd::SetTarget{local_base_, std::nullopt};
    has_local_ = has_local;
    if (!has_local_ && !prefs_.active() && !prefs_.servers.empty()) prefs_.active_server = prefs_.servers.front().id;
    if (prefs_.active())
        retarget();
    else if (!has_local_)
        status_text_ = "No llmquota server yet: add one from its link in Settings.";
}

std::optional<cmd::SetTarget> remote_target(const UiPrefs& prefs) {
    if (const Server* sv = prefs.active()) {
        if (auto l = parse_link(sv->link()).link) {
            std::string host = l->host;
            if (host.starts_with('[')) host = host.substr(1, host.size() - 2);
            return cmd::SetTarget{BaseUrl{l->base_url(), host, l->port, l->https, l->fp}, l->key};
        }
    }
    return std::nullopt;
}

void Controller::retarget() {
    cmd::SetTarget t = remote_target(prefs_).value_or(cmd::SetTarget{local_base_, std::nullopt});
    snapshot_.reset();
    groups_.clear();
    role_.reset();
    if (const Server* sv = prefs_.active(); sv && !sv->role.empty()) role_ = sv->role;
    remote_problem_.reset();
    ready_ = false;
    inflight_.clear();
    settings_pending_ = false;
    status_text_ = "Connecting to " + prefs_.active_alias() + " ...";
    target_ = t;
    link_.commands->push(std::move(t));
}

void Controller::switch_server(const std::string& id) {
    prefs_.active_server = id;
    if (!prefs_.active()) prefs_.active_server.clear();
    save();
    retarget();
}

void Controller::save_server(Server s) {
    const std::string id = s.id;
    auto it = std::find_if(prefs_.servers.begin(), prefs_.servers.end(), [&](const Server& x) { return x.id == id; });
    if (it != prefs_.servers.end())
        *it = std::move(s);
    else
        prefs_.servers.push_back(std::move(s));
    switch_server(id);
}

void Controller::remove_server(const std::string& id) {
    const bool was_active = prefs_.active_server == id;
    std::erase_if(prefs_.servers, [&](const Server& x) { return x.id == id; });
    if (was_active)
        switch_server(has_local_ || prefs_.servers.empty() ? std::string() : prefs_.servers.front().id);
    else
        save();
}

std::vector<ServerRow> Controller::server_rows() const {
    auto state = [&](bool active) {
        if (!active) return ServerRow::State::Idle;
        if (remote_problem_) return ServerRow::State::KeyProblem;
        return ready_ ? ServerRow::State::Connected : ServerRow::State::Connecting;
    };
    std::vector<ServerRow> rows;
    if (has_local_) rows.push_back({"", prefs_.local_name(), "", "", !prefs_.active(), state(!prefs_.active())});
    for (const Server& sv : prefs_.servers) {
        const bool active = prefs_.active_server == sv.id;
        std::string addr = sv.url.starts_with("http://") ? sv.url.substr(7) : sv.url;
        rows.push_back({sv.id, sv.alias, addr, sv.role == "admin" ? "Admin" : sv.role == "read" ? "Read-only" : "", active, state(active)});
    }
    return rows;
}

const Json* Controller::access() {
    if (prefs_.active() || !has_local_) return nullptr;
    if (!access_asked_) {
        access_asked_ = true;
        link_.commands->push(cmd::FetchAccess{});
    }
    return access_ ? &*access_ : nullptr;
}

const DiscoverResponse* Controller::discover() {
    if (prefs_.active() || !has_local_) return nullptr;
    if (!discover_asked_) {
        discover_asked_ = true;
        discovering_ = true;
        link_.commands->push(cmd::Discover{});
    }
    return discover_ ? &*discover_ : nullptr;
}

void Controller::rediscover() {
    if (prefs_.active() || !has_local_) return;
    discover_asked_ = true;
    discovering_ = true;
    link_.commands->push(cmd::Discover{});
}

void Controller::select_cards(std::vector<std::string> shown, bool dismiss_only) {
    if (prefs_.active() || !has_local_) return;
    picker_busy_ = true;
    picker_error_.reset();
    link_.commands->push(cmd::SelectCards{std::move(shown), dismiss_only});
}

void Controller::notify_alerts() {
    if (!snapshot_) return;
    std::vector<std::string> ids;
    for (const auto& a : snapshot_->alerts) ids.push_back(a.id);
    const UiPrefs before = prefs_;
    const auto fresh = prefs_.take_new_alerts(ids);
    if (!(prefs_ == before)) save();
    bool toast = true;
    if (snapshot_->pulse_settings) toast = snapshot_->pulse_settings->settings.alerts.enabled && snapshot_->pulse_settings->settings.alerts.toast;
    if (!toast || !notifier) return;
    for (const auto& id : fresh)
        for (const auto& a : snapshot_->alerts)
            if (a.id == id) notifier(prefs_.active_alias() + ": " + a.message);
}

std::optional<std::int64_t> Controller::seconds_since_fetch() const {
    if (!last_fetch_) return std::nullopt;
    return std::chrono::duration_cast<std::chrono::seconds>(std::chrono::steady_clock::now() - *last_fetch_).count();
}

}  // namespace lq
