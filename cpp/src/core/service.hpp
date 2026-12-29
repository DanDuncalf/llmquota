// Finding and starting llmquotad, the loopback-only base URL, and opening
// links: the same rules as rust/egui/src/service.rs.
#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace lq {

std::string_view current_os();  // "windows", "macos" or "linux"
std::uint64_t now_ms();

struct BaseUrl {
    std::string url;   // normalized: http://host:port, no trailing slash
    std::string host;  // 127.0.0.1, localhost or ::1 (no brackets)
    std::uint16_t port = 8787;
    bool https = false;              // a remote server reached over HTTPS
    std::optional<std::string> fp;   // its certificate's fingerprint, from its link
};

struct BaseUrlResult {
    std::optional<BaseUrl> value;
    std::string error;
};

// Accepts only http:// on 127.0.0.1, localhost or [::1]: no credentials,
// path, query or fragment, so the write token never leaves loopback.
BaseUrlResult validate_base_url(std::string_view raw);
// Parse <data>/shutdown-notice (the serving port written at shutdown start).
std::optional<std::uint16_t> shutdown_notice_port(std::string_view content);

// The port the local daemon serves on, from `<data>/endpoint.json` (it may
// have rolled off a port another program holds).
std::optional<std::uint16_t> endpoint_port(const std::filesystem::path& data);
// `b` on another port.
BaseUrl with_port(BaseUrl b, std::uint16_t port);

using IsFile = std::function<bool(const std::filesystem::path&)>;

// --daemon / LLMQUOTAD first (must exist), else the llmquotad beside this exe.
std::optional<std::filesystem::path> find_daemon(std::optional<std::string_view> explicit_path,
                                                 std::optional<std::filesystem::path> beside_exe,
                                                 const IsFile& is_file);

// At most one start every 15 s while the API is down.
bool should_spawn(bool healthy, std::optional<std::uint64_t> last_spawn_ms, std::uint64_t now);

// argv that opens an http(s) URL with the OS opener, or nullopt for any other URL.
std::optional<std::vector<std::string>> browser_command(std::string_view os, std::string_view url);
bool open_url_detached(std::string_view url);

std::filesystem::path current_exe();
// `name` (plus .exe on Windows) next to this executable, when it exists.
std::optional<std::filesystem::path> sibling_exe(std::string_view name);

// Start llmquotad the way its Launch at Login entry would (`llmquotad --launch`).
bool launch_daemon(const std::filesystem::path& daemon, std::string* error);
// The daemon's data folder (`llmquotad --print-data-dir`).
std::optional<std::filesystem::path> daemon_data_dir(const std::filesystem::path& daemon);

}  // namespace lq
