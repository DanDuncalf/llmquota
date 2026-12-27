#include "core/prefs.hpp"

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
    if (auto it = j.find("compact"); it != j.end()) {
        if (!it->is_boolean()) return {};
        p.compact = it->get<bool>();
    }
    p.sort_mode = normalize_sort_mode(p.sort_mode, !p.custom_order.empty());
    return p;
}

void save_prefs(const std::filesystem::path& path, const UiPrefs& prefs) {
    namespace fs = std::filesystem;
    if (path.has_parent_path()) fs::create_directories(path.parent_path());
    const nlohmann::json j = {{"custom_order", prefs.custom_order}, {"sort_mode", prefs.sort_mode},
                              {"compact", prefs.compact}};
    const fs::path tmp = path.parent_path() / ("." + path.filename().string() + ".tmp." + std::to_string(LQ_GETPID()));
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        out << j.dump(2);
        if (!out) throw fs::filesystem_error("could not write", tmp, std::make_error_code(std::errc::io_error));
    }
    std::error_code ec;
    fs::rename(tmp, path, ec);
    if (ec) {
        fs::remove(tmp);
        throw fs::filesystem_error("could not replace", path, ec);
    }
}

}  // namespace lq
