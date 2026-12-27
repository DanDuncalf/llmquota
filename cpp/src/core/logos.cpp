#include "core/logos.hpp"

#include "core/https.hpp"
#include "core/link.hpp"

#include <cstring>
#include <thread>

#include <httplib.h>

#define STB_IMAGE_IMPLEMENTATION
#define STBI_ONLY_PNG
#define STBI_NO_STDIO
#define STBI_ASSERT(x) ((void)0)
#if defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wconversion"
#pragma GCC diagnostic ignored "-Wshadow"
#pragma GCC diagnostic ignored "-Wpedantic"
#pragma GCC diagnostic ignored "-Wunused-function"
#pragma GCC diagnostic ignored "-Wmissing-field-initializers"
#pragma GCC diagnostic ignored "-Wsign-compare"
#endif
#if defined(_MSC_VER)
#pragma warning(push, 0)
#endif
#include <stb_image.h>
#if defined(_MSC_VER)
#pragma warning(pop)
#endif
#if defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

namespace lq {

std::optional<Logo> decode_png(std::string_view bytes) {
    if (bytes.size() < 8 || bytes.size() > 512 * 1024) return std::nullopt;
    int w = 0, h = 0, n = 0;
    unsigned char* px = stbi_load_from_memory(reinterpret_cast<const stbi_uc*>(bytes.data()), static_cast<int>(bytes.size()),
                                              &w, &h, &n, 4);
    if (!px) return std::nullopt;
    Logo logo;
    if (w > 0 && h > 0 && w <= 1024 && h <= 1024) {
        logo.width = w;
        logo.height = h;
        logo.rgba.assign(px, px + static_cast<std::size_t>(w) * static_cast<std::size_t>(h) * 4);
    }
    stbi_image_free(px);
    if (logo.rgba.empty()) return std::nullopt;
    return logo;
}

namespace {
std::string encode_segment(std::string_view s) {
    static const char* hex = "0123456789ABCDEF";
    std::string out;
    for (unsigned char c : s) {
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.' || c == '~') {
            out += static_cast<char>(c);
        } else {
            out += '%';
            out += hex[c >> 4];
            out += hex[c & 15];
        }
    }
    return out;
}
}  // namespace

LogoFetcher::LogoFetcher(BaseUrl base, std::optional<std::string> key) : base_(std::move(base)), key_(std::move(key)) {}

std::optional<Logo> LogoFetcher::take(const std::string& card_id) {
    std::lock_guard lock(shared_->mu);
    auto it = shared_->entries.find(card_id);
    if (it == shared_->entries.end()) {
        shared_->entries.emplace(card_id, std::pair{State::Pending, Logo{}});
        std::thread([shared = shared_, base = base_, key = key_, card_id] {
            httplib::Client cli = open_client(base.host, base.port, base.https, base.fp);
            cli.set_connection_timeout(2, 0);
            cli.set_read_timeout(20, 0);
            cli.set_follow_location(false);
            cli.set_keep_alive(false);
            std::optional<Logo> logo;
            httplib::Headers headers;
            if (key) headers.emplace(kKeyHeader, *key);
            if (auto res = cli.Get("/api/cards/" + encode_segment(card_id) + "/logo", headers); res && res->status == 200)
                logo = decode_png(res->body);
            std::lock_guard l(shared->mu);
            shared->entries[card_id] = logo ? std::pair{State::Ready, std::move(*logo)} : std::pair{State::Missing, Logo{}};
        }).detach();
        return std::nullopt;
    }
    if (it->second.first != State::Ready) return std::nullopt;
    it->second.first = State::Taken;
    return std::move(it->second.second);
}

}  // namespace lq
