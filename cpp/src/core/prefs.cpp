#include "core/prefs.hpp"

#include <algorithm>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <system_error>

#include <nlohmann/json.hpp>

#ifdef _WIN32
#include <process.h>
#define LQ_GETPID _getpid
#else
#include <unistd.h>
#define LQ_GETPID getpid
#endif

namespace lq {

namespace {
std::string normalize_sort_mode(const std::string& mode, bool has_custom_order) {
    if (mode == "alpha" || mode == "availability" || mode == "underutilized" || mode == "expiring") return mode;
    if (mode == "custom" && has_custom_order) return mode;
    return "alpha";
}
}  // namespace

const Server* UiPrefs::active() const {
    if (active_server.empty()) return nullptr;
    for (const auto& s : servers)
        if (s.id == active_server) return &s;
    return nullptr;
}

Server* UiPrefs::active() { return const_cast<Server*>(static_cast<const UiPrefs*>(this)->active()); }

void UiPrefs::set_order(std::vector<std::string> order) {
    if (Server* s = active()) s->custom_order = std::move(order);
    else custom_order = std::move(order);
}

std::vector<std::string> UiPrefs::take_new_alerts(const std::vector<std::string>& ids) {
    std::vector<std::string>& seen = active() ? active()->alerts_seen : alerts_seen;
    std::vector<std::string> fresh;
    for (const auto& id : ids)
        if (std::find(seen.begin(), seen.end(), id) == seen.end()) fresh.push_back(id);
    seen = ids;
    return fresh;
}

namespace {
std::vector<std::string> strings(const nlohmann::json& j, const char* key) {
    std::vector<std::string> out;
    if (auto it = j.find(key); it != j.end() && it->is_array())
        for (const auto& v : *it)
            if (v.is_string()) out.push_back(v.get<std::string>());
    return out;
}

std::string str(const nlohmann::json& j, const char* key) {
    auto it = j.find(key);
    return it != j.end() && it->is_string() ? it->get<std::string>() : std::string();
}
}  // namespace

UiPrefs load_prefs(const std::filesystem::path& path) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return {};
    std::stringstream buf;
    buf << in.rdbuf();
    const nlohmann::json j = nlohmann::json::parse(buf.str(), nullptr, false);
    if (!j.is_object()) return {};
    UiPrefs p;
    if (auto it = j.find("custom_order"); it != j.end()) {
        if (!it->is_array()) return {};
        for (const auto& k : *it) {
            if (!k.is_string()) return {};
            p.custom_order.push_back(k.get<std::string>());
        }
    }
    if (auto it = j.find("sort_mode"); it != j.end()) {
        if (!it->is_string()) return {};
        p.sort_mode = it->get<std::string>();
    }
    if (auto it = j.find("sort_reversed"); it != j.end() && it->is_boolean()) p.sort_reversed = it->get<bool>();
    auto choice = [&](const char* key, std::initializer_list<const char*> allowed, std::string& out) {
        auto it = j.find(key);
        if (it == j.end() || !it->is_string()) return;
        for (const char* a : allowed)
            if (*it == a) out = a;
    };
    choice("layout", {"list", "cards"}, p.layout);
    choice("theme", {"system", "light", "dark"}, p.theme);
    choice("on_top", {"list", "always", "off"}, p.on_top);
    if (auto it = j.find("hide_unavailable"); it != j.end() && it->is_boolean()) p.hide_unavailable = it->get<bool>();
    if (auto it = j.find("card_style"); it != j.end() && it->is_string()) p.card_style = it->get<std::string>() == "dials" ? "dials" : "bars";
    auto size = [&](const char* key, float& out) {
        if (auto it = j.find(key); it != j.end() && it->is_number()) {
            const double v = it->get<double>();
            if (v >= 200.0 && v <= 20000.0) out = static_cast<float>(v);
        }
    };
    size("list_width", p.list_width);
    size("cards_width", p.cards_width);
    size("cards_height", p.cards_height);
    if (auto it = j.find("window_pos"); it != j.end() && it->is_array() && it->size() == 2 && (*it)[0].is_number_integer() &&
                                        (*it)[1].is_number_integer()) {
        const int x = (*it)[0].get<int>(), y = (*it)[1].get<int>();
        if (std::abs(x) < 20000 && std::abs(y) < 20000) p.window_pos = std::pair{x, y};
    }
    if (auto it = j.find("views_local"); it != j.end() && it->is_boolean()) p.views_local = it->get<bool>();
    if (auto it = j.find("view_seconds"); it != j.end() && it->is_number_integer()) p.view_seconds = it->get<std::int64_t>();
    if (p.view_seconds <= 0) p.views_local = false;
    if (auto it = j.find("card_views"); it != j.end() && it->is_object())
        for (const auto& [k, v] : it->items())
            if (v.is_number_integer() && v.get<std::int64_t>() > 0) p.card_views[k] = v.get<std::int64_t>();
    if (auto it = j.find("servers"); it != j.end() && it->is_array()) {
        for (const auto& v : *it) {
            if (!v.is_object()) continue;
            Server sv{str(v, "id"), str(v, "alias"), str(v, "url"), str(v, "key"), std::nullopt, str(v, "role"),
                      strings(v, "custom_order"), strings(v, "alerts_seen"), str(v, "added_at")};
            if (const std::string fp = str(v, "fp"); !fp.empty()) sv.fp = fp;
            if (!sv.id.empty() && !sv.url.empty()) p.servers.push_back(std::move(sv));
        }
    }
    p.active_server = str(j, "active_server");
    if (!p.active()) p.active_server.clear();
    p.local_alias = str(j, "local_alias");
    p.alerts_seen = strings(j, "alerts_seen");
    p.sort_mode = normalize_sort_mode(p.sort_mode, !p.custom_order.empty());
    return p;
}

void save_prefs(const std::filesystem::path& path, const UiPrefs& prefs) {
    namespace fs = std::filesystem;
    if (path.has_parent_path()) fs::create_directories(path.parent_path());
    nlohmann::json j = {{"custom_order", prefs.custom_order}, {"sort_mode", prefs.sort_mode},
                              {"sort_reversed", prefs.sort_reversed},
                              {"layout", prefs.layout},           {"theme", prefs.theme},
                              {"hide_unavailable", prefs.hide_unavailable}, {"card_style", prefs.card_style}, {"on_top", prefs.on_top}};
    nlohmann::json& jm = j;
    if (prefs.list_width > 0.0f) jm["list_width"] = prefs.list_width;
    if (prefs.cards_width > 0.0f) jm["cards_width"] = prefs.cards_width;
    if (prefs.cards_height > 0.0f) jm["cards_height"] = prefs.cards_height;
    if (prefs.window_pos) jm["window_pos"] = {prefs.window_pos->first, prefs.window_pos->second};
    jm["views_local"] = prefs.views_local;
    jm["view_seconds"] = prefs.view_seconds;
    jm["card_views"] = prefs.card_views;
    jm["servers"] = nlohmann::json::array();
    for (const auto& sv : prefs.servers) {
        nlohmann::json js = {{"id", sv.id}, {"alias", sv.alias}, {"url", sv.url}, {"key", sv.key}, {"role", sv.role},
                             {"custom_order", sv.custom_order}, {"alerts_seen", sv.alerts_seen}, {"added_at", sv.added_at}};
        if (sv.fp) js["fp"] = *sv.fp;
        jm["servers"].push_back(std::move(js));
    }
    jm["active_server"] = prefs.active_server;
    jm["local_alias"] = prefs.local_alias;
    jm["alerts_seen"] = prefs.alerts_seen;
    const fs::path tmp = path.parent_path() / ("." + path.filename().string() + ".tmp." + std::to_string(LQ_GETPID()));
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        out << j.dump(2);
        if (!out) throw fs::filesystem_error("could not write", tmp, std::make_error_code(std::errc::io_error));
    }
    // It holds remote servers' keys: this user only.
    std::error_code perm_ec;
    fs::permissions(tmp, fs::perms::owner_read | fs::perms::owner_write, fs::perm_options::replace, perm_ec);
    std::error_code ec;
    fs::rename(tmp, path, ec);
    if (ec) {
        fs::remove(tmp);
        throw fs::filesystem_error("could not replace", path, ec);
    }
}

}  // namespace lq
