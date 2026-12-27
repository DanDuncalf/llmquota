#include "core/servers.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <format>
#include <random>

#include <httplib.h>

#include "core/https.hpp"
#include "core/model.hpp"

namespace lq {

LinkCheck check_link(const Link& link) {
    std::string host = link.host;
    if (host.starts_with('[')) host = host.substr(1, host.size() - 2);
    if (link.https && !https_supported())
        return {LinkCheck::Kind::Refused, "This build can't open https:// links (it was built without OpenSSL)."};
    httplib::Client cli = open_client(host, link.port, link.https, link.fp);
    cli.set_connection_timeout(6, 0);
    cli.set_read_timeout(6, 0);
    cli.set_follow_location(false);
    cli.set_keep_alive(false);
    auto res = cli.Get("/api/access", httplib::Headers{{kKeyHeader, link.key}, {"Accept", "application/json"}});
    if (pin_refused(res))
        return {LinkCheck::Kind::Refused, "That server's certificate doesn't match this link. Get a new link from it."};
    if (!res)
        return {LinkCheck::Kind::Unreachable,
                std::format("Can't reach {}. It may be off, or its LAN connections are off.", link.base_url())};
    const Json j = Json::parse(res->body, nullptr, false);
    if (res->status == 200) {
        if (j.is_object() && j.contains("role") && j["role"].is_string()) return {LinkCheck::Kind::Ok, j["role"].get<std::string>()};
        // An older server answers with no role: it checks no key.
        return {LinkCheck::Kind::Refused, "That server doesn't check keys. Update llmquota there."};
    }
    if (j.is_object() && j.contains("error") && j["error"].is_string())
        return {LinkCheck::Kind::Refused, key_problem_message(j["error"].get<std::string>(), "The server")};
    if (res->status == 404)
        return {LinkCheck::Kind::Refused, "That address answered, but it isn't an llmquota server (or it is too old for keys)."};
    return {LinkCheck::Kind::Refused, std::format("That address answered HTTP {}, but it isn't an llmquota server.", res->status)};
}

namespace {
std::optional<std::array<unsigned, 4>> ipv4(std::string_view s) {
    std::array<unsigned, 4> o{};
    std::size_t i = 0;
    for (unsigned& part : o) {
        if (i >= s.size() || s[i] < '0' || s[i] > '9') return std::nullopt;
        unsigned v = 0, digits = 0;
        while (i < s.size() && s[i] >= '0' && s[i] <= '9' && digits < 4) v = v * 10 + unsigned(s[i++] - '0'), ++digits;
        if (v > 255 || digits > 3) return std::nullopt;
        part = v;
        if (&part != &o[3]) {
            if (i >= s.size() || s[i] != '.') return std::nullopt;
            ++i;
        }
    }
    if (i != s.size()) return std::nullopt;
    return o;
}
}  // namespace

bool is_public_host(std::string_view host) {
    if (host.starts_with('[') && host.ends_with(']')) {
        std::string h(host.substr(1, host.size() - 2));
        std::transform(h.begin(), h.end(), h.begin(), [](unsigned char c) { return char(std::tolower(c)); });
        if (h == "::1") return false;
        // fc00::/7 (unique local) and fe80::/10 (link local)
        const std::size_t colon = h.find(':');
        const std::string first = h.substr(0, colon);
        if (first.empty()) return h != "::1";
        unsigned seg = 0;
        try {
            seg = unsigned(std::stoul(first, nullptr, 16));
        } catch (...) {
            return false;
        }
        return !((seg & 0xfe00u) == 0xfc00u || (seg & 0xffc0u) == 0xfe80u);
    }
    auto o = ipv4(host);
    if (!o) return false;  // a name: usually local (name.local, a tailnet)
    const auto [a, b, c, d] = *o;
    const bool priv = a == 10 || (a == 172 && b >= 16 && b <= 31) || (a == 192 && b == 168) || a == 127 ||
                      (a == 169 && b == 254) || (a == 100 && (b & 0xC0u) == 64);
    return !priv;
}

bool is_this_computer(std::string_view host) { return host == "127.0.0.1" || host == "localhost" || host == "[::1]"; }

namespace {
std::string new_id() {
    static constexpr char kAlpha[] = "0123456789abcdefghjkmnpqrstvwxyz";
    std::random_device rd;
    std::string id = "s-";
    for (int i = 0; i < 8; ++i) id += kAlpha[rd() % 32];
    return id;
}
std::string now_rfc3339() {
    using namespace std::chrono;
    const auto now = floor<seconds>(system_clock::now());
    const auto day_start = floor<days>(now);
    const year_month_day d{day_start};
    const auto secs = (now - day_start).count();
    return std::format("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", int(d.year()), unsigned(d.month()), unsigned(d.day()), secs / 3600,
                       secs / 60 % 60, secs % 60);
}
}  // namespace

Server server_from_link(const UiPrefs& prefs, const std::optional<std::string>& editing, std::string_view alias,
                        const Link& link, std::string role) {
    const std::string base = link.base_url();
    const Server* existing = nullptr;
    for (const Server& s : prefs.servers)
        if (editing && s.id == *editing) existing = &s;
    if (!existing)
        for (const Server& s : prefs.servers)
            if (s.url == base) existing = &s;
    Server s = existing ? *existing : Server{};
    if (!existing) s.id = new_id(), s.added_at = now_rfc3339();
    std::string a(alias);
    a.erase(0, a.find_first_not_of(" \t\r\n"));
    a.erase(a.find_last_not_of(" \t\r\n") + 1);
    if (a.empty()) a = existing ? existing->alias : link.name.value_or(link.host);
    s.alias = a;
    s.url = base;
    s.key = link.key;
    s.fp = link.fp;
    s.role = std::move(role);
    return s;
}

}  // namespace lq
