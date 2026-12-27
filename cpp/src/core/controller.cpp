#include "core/controller.hpp"

#include <cmath>
#include <algorithm>

#include "core/compact.hpp"

namespace lq {

Controller::Controller(WorkerLink link, std::optional<std::filesystem::path> prefs_path)
    : link_(std::move(link)), prefs_path_(std::move(prefs_path)) {
    if (prefs_path_) prefs_ = load_prefs(*prefs_path_);
}

bool Controller::send(Command c) {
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
            ready_ = true;
            refreshing_ = false;
            last_fetch_ = std::chrono::steady_clock::now();
            rebuild_groups();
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
    sort_groups(groups_, sort_mode(), prefs_.custom_order, snapshot_->cards, now_epoch());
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

void Controller::toggle_layout() {
    prefs_.layout = prefs_.list_layout() ? "cards" : "list";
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
    prefs_.custom_order = std::move(*next);
    prefs_.sort_mode = std::string(sort_mode_str(SortMode::Custom));
    save();
    rebuild_groups();
}

std::optional<std::int64_t> Controller::seconds_since_fetch() const {
    if (!last_fetch_) return std::nullopt;
    return std::chrono::duration_cast<std::chrono::seconds>(std::chrono::steady_clock::now() - *last_fetch_).count();
}

}  // namespace lq
