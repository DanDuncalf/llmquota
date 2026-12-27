// Provider logos for the compact list: GET /api/cards/:id/logo on the
// loopback API (the daemon fetches the site favicon as PNG and caches it),
// one background request per card, decoded to RGBA for a texture.
#pragma once

#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "core/service.hpp"

namespace lq {

struct Logo {
    int width = 0, height = 0;
    std::vector<std::uint8_t> rgba;  // straight alpha, row by row
};

// PNG bytes to RGBA8; nullopt for anything that is not a PNG.
std::optional<Logo> decode_png(std::string_view bytes);

class LogoFetcher {
public:
    // `key` is a remote server's access key, sent with each request.
    explicit LogoFetcher(BaseUrl base, std::optional<std::string> key = std::nullopt);
    // The decoded logo, once, the first time it is ready (the caller keeps
    // the texture). Starts the request on first use; nullopt while pending,
    // after it was taken, or when the card has no logo.
    std::optional<Logo> take(const std::string& card_id);

private:
    enum class State { Pending, Ready, Taken, Missing };
    struct Shared {
        std::mutex mu;
        std::map<std::string, std::pair<State, Logo>> entries;
    };
    BaseUrl base_;
    std::optional<std::string> key_;
    std::shared_ptr<Shared> shared_ = std::make_shared<Shared>();
};

}  // namespace lq
