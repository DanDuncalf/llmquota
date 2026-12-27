// Remote access links and keys, as in rust/core/src/{link,access}.rs:
// http://host:port/#key=<26 Crockford base32 chars>[&fp=...][&name=...].
// rust/vectors/links.json is the table both parsers are tested against.
#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>

namespace lq {

inline constexpr std::size_t kKeyLen = 26;
inline constexpr std::size_t kFpLen = 52;
inline constexpr const char* kKeyHeader = "X-LLMQuota-Key";

// A pasted key in canonical form (upper case, no hyphens or spaces; O->0,
// I/L->1), if it is exactly 128 bits.
std::optional<std::string> normalize_key(std::string_view s);

enum class LinkError { NoScheme, NotALink, NoKey, ShortKey, BadKey, NoFingerprint };
const char* link_error_code(LinkError e);
const char* link_error_message(LinkError e);

struct Link {
    bool https = false;
    std::string host;  // as in a URL: an IPv6 address keeps its brackets
    std::uint16_t port = 8787;
    std::string key;
    std::optional<std::string> fp;
    std::optional<std::string> name;

    std::string base_url() const;  // http://host:port
    std::string format() const;    // the link as generated
    bool operator==(const Link&) const = default;
};

struct LinkResult {
    std::optional<Link> link;
    LinkError error = LinkError::NotALink;
};
LinkResult parse_link(std::string_view raw);

// What the window says when a remote server refuses this computer.
std::string key_problem_message(std::string_view code, std::string_view alias);

}  // namespace lq
