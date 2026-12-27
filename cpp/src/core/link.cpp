#include "core/link.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <format>
#include <vector>

namespace lq {

namespace {
constexpr std::string_view kCrockford = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

int digit(char c) {
    c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
    if (c == 'O') c = '0';
    if (c == 'I' || c == 'L') c = '1';
    const auto p = kCrockford.find(c);
    return p == std::string_view::npos ? -1 : static_cast<int>(p);
}

std::string key_chars(std::string_view s) {
    std::string out;
    for (char c : s)
        if (!std::isspace(static_cast<unsigned char>(c)) && c != '-') out.push_back(c);
    return out;
}

std::string lower(std::string_view s) {
    std::string out(s);
    for (char& c : out) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return out;
}

bool all_digits(std::string_view s) {
    return !s.empty() && std::all_of(s.begin(), s.end(), [](char c) { return c >= '0' && c <= '9'; });
}

bool parse_ipv4(std::string_view s) {
    int parts = 0;
    std::size_t start = 0;
    while (true) {
        const auto dot = s.find('.', start);
        const auto part = s.substr(start, dot == std::string_view::npos ? std::string_view::npos : dot - start);
        if (!all_digits(part) || part.size() > 3 || (part.size() > 1 && part[0] == '0')) return false;
        if (std::stoi(std::string(part)) > 255) return false;
        ++parts;
        if (dot == std::string_view::npos) break;
        start = dot + 1;
    }
    return parts == 4;
}

// Hex groups with at most one "::" and an optional dotted IPv4 tail; no zone ids.
bool parse_ipv6(std::string_view s) {
    if (s.empty() || s.find('%') != std::string_view::npos) return false;
    const auto dbl = s.find("::");
    if (dbl != std::string_view::npos && s.find("::", dbl + 1) != std::string_view::npos) return false;
    int groups = 0;
    bool v4 = false;
    std::size_t i = 0;
    while (i <= s.size()) {
        auto end = s.find(':', i);
        if (end == std::string_view::npos) end = s.size();
        const auto g = s.substr(i, end - i);
        if (g.empty()) {
            if (!(dbl != std::string_view::npos && (i == dbl || i == dbl + 1 || i == dbl + 2))) return false;
        } else if (end == s.size() && g.find('.') != std::string_view::npos) {
            if (!parse_ipv4(g)) return false;
            v4 = true;
        } else {
            if (g.size() > 4 || !std::all_of(g.begin(), g.end(), [](char c) { return std::isxdigit(static_cast<unsigned char>(c)); }))
                return false;
            ++groups;
        }
        if (end == s.size()) break;
        i = end + 1;
    }
    const int total = groups + (v4 ? 2 : 0);
    return dbl != std::string_view::npos ? total < 8 : total == 8;
}

bool valid_hostname(std::string_view h) {
    if (h.empty() || h.size() > 253) return false;
    std::size_t i = 0;
    while (true) {
        const auto dot = h.find('.', i);
        const auto label = h.substr(i, dot == std::string_view::npos ? std::string_view::npos : dot - i);
        if (label.empty() || label.size() > 63 || label.front() == '-' || label.back() == '-') return false;
        for (char c : label)
            if (!std::isalnum(static_cast<unsigned char>(c)) && c != '-') return false;
        if (dot == std::string_view::npos) return true;
        i = dot + 1;
    }
}

std::string pct_decode(std::string_view s) {
    std::string out;
    for (std::size_t i = 0; i < s.size(); ++i) {
        if (s[i] == '%' && i + 2 < s.size() && std::isxdigit(static_cast<unsigned char>(s[i + 1])) &&
            std::isxdigit(static_cast<unsigned char>(s[i + 2]))) {
            out.push_back(static_cast<char>(std::stoi(std::string(s.substr(i + 1, 2)), nullptr, 16)));
            i += 2;
        } else if (s[i] == '+') {
            out.push_back(' ');
        } else {
            out.push_back(s[i]);
        }
    }
    return out;
}

std::string pct_encode(std::string_view s) {
    std::string out;
    for (unsigned char c : s) {
        if (std::isalnum(c) || c == '-' || c == '.' || c == '_' || c == '~')
            out.push_back(static_cast<char>(c));
        else
            out += std::format("%{:02X}", c);
    }
    return out;
}

std::string trim(std::string_view s, std::string_view chars) {
    const auto b = s.find_first_not_of(chars);
    if (b == std::string_view::npos) return {};
    const auto e = s.find_last_not_of(chars);
    return std::string(s.substr(b, e - b + 1));
}
}  // namespace

std::optional<std::string> normalize_key(std::string_view s) {
    const std::string chars = key_chars(s);
    if (chars.size() != kKeyLen) return std::nullopt;
    std::string out;
    for (std::size_t i = 0; i < chars.size(); ++i) {
        const int v = digit(chars[i]);
        if (v < 0 || (i == 0 && v > 7)) return std::nullopt;  // the first digit holds 3 of the 128 bits
        out.push_back(kCrockford[static_cast<std::size_t>(v)]);
    }
    return out;
}

const char* link_error_code(LinkError e) {
    switch (e) {
        case LinkError::NoScheme: return "no_scheme";
        case LinkError::NotALink: return "not_a_link";
        case LinkError::NoKey: return "no_key";
        case LinkError::ShortKey: return "short_key";
        case LinkError::BadKey: return "bad_key";
        case LinkError::NoFingerprint: return "no_fingerprint";
    }
    return "not_a_link";
}

const char* link_error_message(LinkError e) {
    switch (e) {
        case LinkError::NoScheme: return "Paste the whole link, starting with http:// or https://";
        case LinkError::NotALink: return "That isn't an llmquota link";
        case LinkError::NoKey: return "The key is missing";
        case LinkError::ShortKey: return "The key looks cut off (needs 26 characters)";
        case LinkError::BadKey: return "The key has characters a key can't have";
        case LinkError::NoFingerprint: return "This https link is missing its certificate fingerprint";
    }
    return "That isn't an llmquota link";
}

std::string Link::base_url() const { return std::format("{}://{}:{}", https ? "https" : "http", host, port); }

std::string Link::format() const {
    std::string s = std::format("{}/#key={}", base_url(), key);
    if (https && fp) s += "&fp=" + *fp;
    if (name) s += "&name=" + pct_encode(*name);
    return s;
}

LinkResult parse_link(std::string_view raw) {
    const std::string s = trim(trim(raw, " \t\r\n"), "\"'<>");
    const std::string low = lower(s);
    Link l;
    std::string_view rest;
    if (low.starts_with("https://")) {
        l.https = true;
        rest = std::string_view(s).substr(8);
    } else if (low.starts_with("http://")) {
        rest = std::string_view(s).substr(7);
    } else {
        return {std::nullopt, s.find("://") != std::string::npos ? LinkError::NotALink : LinkError::NoScheme};
    }
    const auto hash = rest.find('#');
    const auto before = rest.substr(0, hash);
    const auto frag = hash == std::string_view::npos ? std::string_view{} : rest.substr(hash + 1);
    const auto slash = before.find('/');
    const auto auth = before.substr(0, slash);
    const auto path = slash == std::string_view::npos ? std::string_view{} : before.substr(slash);
    if (auth.find('@') != std::string_view::npos || before.find('?') != std::string_view::npos || !(path.empty() || path == "/"))
        return {std::nullopt, LinkError::NotALink};
    std::string_view port_part;
    if (auth.starts_with('[')) {
        const auto close = auth.find(']');
        if (close == std::string_view::npos || !parse_ipv6(auth.substr(1, close - 1))) return {std::nullopt, LinkError::NotALink};
        l.host = "[" + lower(auth.substr(1, close - 1)) + "]";
        port_part = auth.substr(close + 1);
    } else {
        const auto colon = auth.rfind(':');
        const auto h = lower(auth.substr(0, colon));
        port_part = colon == std::string_view::npos ? std::string_view{} : auth.substr(colon);
        const bool numeric = std::all_of(h.begin(), h.end(), [](char c) { return (c >= '0' && c <= '9') || c == '.'; });
        if (!parse_ipv4(h) && (!valid_hostname(h) || numeric)) return {std::nullopt, LinkError::NotALink};
        l.host = h;
    }
    if (!port_part.empty()) {
        if (!port_part.starts_with(':') || !all_digits(port_part.substr(1)) || port_part.size() > 6) return {std::nullopt, LinkError::NotALink};
        const int p = std::stoi(std::string(port_part.substr(1)));
        if (p < 1 || p > 65535) return {std::nullopt, LinkError::NotALink};
        l.port = static_cast<std::uint16_t>(p);
    }
    std::optional<std::string> key, fp;
    std::size_t i = 0;
    while (i < frag.size()) {
        auto amp = frag.find('&', i);
        if (amp == std::string_view::npos) amp = frag.size();
        const auto pair = frag.substr(i, amp - i);
        const auto eq = pair.find('=');
        const auto k = pair.substr(0, eq);
        const auto v = eq == std::string_view::npos ? std::string_view{} : pair.substr(eq + 1);
        if (k == "key") key = pct_decode(v);
        if (k == "fp") {
            std::string f(v);
            for (char& c : f) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
            fp = f;
        }
        if (k == "name") {
            auto n = pct_decode(v);
            if (!trim(n, " \t").empty()) l.name = n; else l.name.reset();
        }
        i = amp + 1;
    }
    if (!key || trim(*key, " \t").empty()) return {std::nullopt, LinkError::NoKey};
    if (key_chars(*key).size() < kKeyLen) return {std::nullopt, LinkError::ShortKey};
    const auto norm = normalize_key(*key);
    if (!norm) return {std::nullopt, LinkError::BadKey};
    l.key = *norm;
    if (fp) {
        if (fp->size() != kFpLen || !std::all_of(fp->begin(), fp->end(), [](char c) { return kCrockford.find(c) != std::string_view::npos; }))
            return {std::nullopt, LinkError::NotALink};
    }
    if (l.https && !fp) return {std::nullopt, LinkError::NoFingerprint};
    if (l.https) l.fp = fp;
    return {l, LinkError::NotALink};
}

std::string key_problem_message(std::string_view code, std::string_view alias) {
    if (code == "key_required" || code == "key_invalid") return std::format("{} rejected this computer's key. It may have been reset.", alias);
    if (code == "lan_off") return std::format("{} has LAN connections turned off.", alias);
    if (code == "too_many_attempts") return "Too many wrong keys from this computer. Try again later.";
    if (code == "tls_required") return std::string(alias) + " now uses HTTPS. Paste its new https:// link.";
    if (code == "cert_mismatch") return std::string(alias) + "'s certificate doesn't match the link this computer has. Paste its new link.";
    return std::format("{} refused this computer ({}).", alias, code);
}

}  // namespace lq
