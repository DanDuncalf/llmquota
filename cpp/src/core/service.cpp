#include "core/service.hpp"

#include <algorithm>
#include <cctype>
#include <charconv>
#include <chrono>
#include <cstdlib>
#include <fstream>
#include <iterator>

#include <nlohmann/json.hpp>

#include "core/process.hpp"

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <shellapi.h>
#pragma comment(lib, "shell32.lib")
#elif defined(__APPLE__)
#include <mach-o/dyld.h>
#endif

namespace lq {

std::string_view current_os() {
#if defined(_WIN32)
    return "windows";
#elif defined(__APPLE__)
    return "macos";
#else
    return "linux";
#endif
}

std::uint64_t now_ms() {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count());
}

namespace {
std::string trim(std::string_view s) {
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.front()))) s.remove_prefix(1);
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.back()))) s.remove_suffix(1);
    return std::string(s);
}

std::string lower(std::string s) {
    std::ranges::transform(s, s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}
}  // namespace

BaseUrlResult validate_base_url(std::string_view raw_in) {
    const std::string raw = trim(raw_in);
    const auto fail = [](std::string e) { return BaseUrlResult{std::nullopt, std::move(e)}; };
    const auto scheme_end = raw.find("://");
    if (scheme_end == std::string::npos) return fail("base URL must be http:// on loopback");
    if (lower(raw.substr(0, scheme_end)) != "http") return fail("base URL must use http://");
    std::string_view rest = std::string_view(raw).substr(scheme_end + 3);
    const auto auth_end = rest.find_first_of("/?#");
    std::string_view authority = rest.substr(0, auth_end);
    std::string_view tail = auth_end == std::string_view::npos ? std::string_view() : rest.substr(auth_end);
    if (authority.find('@') != std::string_view::npos) return fail("base URL must not contain credentials");
    if (tail.find_first_of("?#") != std::string_view::npos) return fail("base URL must not contain query or fragment");
    if (!tail.empty() && tail != "/") return fail("base URL must not include a path");

    std::string host;
    std::string_view port_text;
    if (authority.starts_with('[')) {
        const auto close = authority.find(']');
        if (close == std::string_view::npos) return fail("base URL must be http:// on loopback");
        host = lower(std::string(authority.substr(1, close - 1)));
        std::string_view after = authority.substr(close + 1);
        if (!after.empty()) {
            if (after.front() != ':') return fail("base URL must be http:// on loopback");
            port_text = after.substr(1);
        }
    } else {
        const auto colon = authority.rfind(':');
        host = lower(std::string(authority.substr(0, colon)));
        if (colon != std::string_view::npos) port_text = authority.substr(colon + 1);
    }
    if (host != "127.0.0.1" && host != "localhost" && host != "::1")
        return fail("base URL host must be 127.0.0.1, localhost or [::1]");
    std::uint16_t port = 8787;
    if (!port_text.empty()) {
        unsigned value = 0;
        auto [end, ec] = std::from_chars(port_text.data(), port_text.data() + port_text.size(), value);
        if (ec != std::errc() || end != port_text.data() + port_text.size() || value == 0 || value > 65535)
            return fail("base URL port must be 1-65535");
        port = static_cast<std::uint16_t>(value);
    }
    const std::string host_fmt = host.find(':') != std::string::npos ? "[" + host + "]" : host;
    return BaseUrlResult{BaseUrl{"http://" + host_fmt + ":" + std::to_string(port), host, port, false, std::nullopt}, {}};
}

std::optional<std::uint16_t> shutdown_notice_port(std::string_view content) {
    const std::string t = trim(content);
    if (t.empty()) return std::nullopt;
    unsigned long v = 0;
    for (char c : t) {
        if (c < '0' || c > '9') return std::nullopt;
        v = v * 10 + static_cast<unsigned long>(c - '0');
        if (v > 65535) return std::nullopt;
    }
    return v == 0 ? std::nullopt : std::optional<std::uint16_t>(static_cast<std::uint16_t>(v));
}

std::optional<std::filesystem::path> find_daemon(std::optional<std::string_view> explicit_path,
                                                 std::optional<std::filesystem::path> beside_exe,
                                                 const IsFile& is_file) {
    if (explicit_path) {
        const std::string p = trim(*explicit_path);
        if (!p.empty()) {
            std::filesystem::path path(p);
            return is_file(path) ? std::optional(path) : std::nullopt;
        }
    }
    return beside_exe;
}

bool should_spawn(bool healthy, std::optional<std::uint64_t> last_spawn_ms, std::uint64_t now) {
    if (healthy) return false;
    if (!last_spawn_ms) return true;
    return now >= *last_spawn_ms && now - *last_spawn_ms >= 15'000;
}

std::optional<std::vector<std::string>> browser_command(std::string_view os, std::string_view url) {
    std::string_view rest;
    if (url.starts_with("https://"))
        rest = url.substr(8);
    else if (url.starts_with("http://"))
        rest = url.substr(7);
    else
        return std::nullopt;
    if (std::ranges::any_of(url, [](unsigned char c) { return c <= 0x20 || c == 0x7f; })) return std::nullopt;
    const std::string_view host = rest.substr(0, rest.find_first_of("/?#"));
    if (host.empty() || host.front() == '@' || host.front() == ':') return std::nullopt;
    const std::string u(url);
    if (os == "windows") return std::vector<std::string>{"rundll32", "url.dll,FileProtocolHandler", u};
    if (os == "macos") return std::vector<std::string>{"open", u};
    return std::vector<std::string>{"xdg-open", u};
}

namespace {
std::optional<std::filesystem::path> find_on_path(const std::string& name) {
#ifdef _WIN32
    if (name == "rundll32") {
        wchar_t dir[MAX_PATH];
        const UINT n = GetSystemDirectoryW(dir, MAX_PATH);
        if (n > 0 && n < MAX_PATH) return std::filesystem::path(dir) / L"rundll32.exe";
    }
    return std::nullopt;
#else
    if (name.find('/') != std::string::npos) return std::filesystem::path(name);
    const char* path = std::getenv("PATH");
    std::string_view rest = path ? path : "/usr/bin:/bin";
    while (!rest.empty()) {
        const auto colon = rest.find(':');
        const std::string_view dir = rest.substr(0, colon);
        if (!dir.empty()) {
            std::error_code ec;
            const auto candidate = std::filesystem::path(dir) / name;
            if (std::filesystem::is_regular_file(candidate, ec)) return candidate;
        }
        if (colon == std::string_view::npos) break;
        rest.remove_prefix(colon + 1);
    }
    return std::nullopt;
#endif
}
}  // namespace

bool open_url_detached(std::string_view url) {
    auto argv = browser_command(current_os(), url);
    if (!argv) return false;
#ifdef _WIN32
    const std::string u(url);
    const int wlen = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, u.c_str(), static_cast<int>(u.size()), nullptr, 0);
    if (wlen <= 0) return false;
    std::wstring wide(static_cast<size_t>(wlen), L'\0');
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, u.c_str(), static_cast<int>(u.size()), wide.data(), wlen) != wlen) return false;
    const HINSTANCE r = ShellExecuteW(nullptr, L"open", wide.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
    return reinterpret_cast<INT_PTR>(r) > 32;
#else
    auto exe = find_on_path(argv->front());
    if (!exe) return false;
    return spawn_detached(*exe, std::vector<std::string>(argv->begin() + 1, argv->end()), nullptr);
#endif
}

std::filesystem::path current_exe() {
#ifdef _WIN32
    std::wstring buf(MAX_PATH, L'\0');
    for (;;) {
        const DWORD n = GetModuleFileNameW(nullptr, buf.data(), static_cast<DWORD>(buf.size()));
        if (n < buf.size()) {
            buf.resize(n);
            return buf;
        }
        buf.resize(buf.size() * 2);
    }
#elif defined(__APPLE__)
    std::uint32_t size = 0;
    _NSGetExecutablePath(nullptr, &size);
    std::string buf(size, '\0');
    if (_NSGetExecutablePath(buf.data(), &size) != 0) return {};
    std::error_code ec;
    auto p = std::filesystem::weakly_canonical(buf.c_str(), ec);
    return ec ? std::filesystem::path(buf.c_str()) : p;
#else
    std::error_code ec;
    return std::filesystem::read_symlink("/proc/self/exe", ec);
#endif
}

std::optional<std::filesystem::path> sibling_exe(std::string_view name) {
    const auto me = current_exe();
    if (me.empty()) return std::nullopt;
#ifdef _WIN32
    const std::string file = std::string(name) + ".exe";
#else
    const std::string file(name);
#endif
    const auto p = me.parent_path() / file;
    std::error_code ec;
    return std::filesystem::is_regular_file(p, ec) ? std::optional(p) : std::nullopt;
}

bool launch_daemon(const std::filesystem::path& daemon, std::string* error) {
    return spawn_detached(daemon, {"--launch"}, error);
}

std::optional<std::filesystem::path> daemon_data_dir(const std::filesystem::path& daemon) {
    auto out = run_capture(daemon, {"--print-data-dir"}, std::chrono::seconds(5));
    if (!out) return std::nullopt;
    const std::string line = trim(*out);
    if (line.empty() || line.find('\n') != std::string::npos) return std::nullopt;
    return std::filesystem::path(std::u8string(line.begin(), line.end()));
}

std::optional<std::uint16_t> endpoint_port(const std::filesystem::path& data) {
    std::ifstream in(data / "endpoint.json", std::ios::binary);
    if (!in) return std::nullopt;
    const std::string text((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
    const auto j = nlohmann::json::parse(text, nullptr, false);
    if (!j.is_object() || !j.contains("port") || !j["port"].is_number_unsigned()) return std::nullopt;
    const auto p = j["port"].get<std::uint64_t>();
    if (p == 0 || p > 65535) return std::nullopt;
    return static_cast<std::uint16_t>(p);
}

BaseUrl with_port(BaseUrl b, std::uint16_t port) {
    b.port = port;
    const std::string host = b.host.find(':') != std::string::npos ? "[" + b.host + "]" : b.host;
    b.url = (b.https ? "https://" : "http://") + host + ":" + std::to_string(port);
    return b;
}

}  // namespace lq
