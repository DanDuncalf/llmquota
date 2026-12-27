// One HTTP client per request, for this computer's server (plain HTTP) or a
// remote one. An https:// server is trusted only when its certificate's
// SHA-256 matches the fingerprint in its link, so no certificate authority is
// involved. HTTPS needs a build with OpenSSL (-DLLMQUOTA_HTTPS=ON).
#pragma once

#include <cstdint>
#include <optional>
#include <string>

#include <httplib.h>

namespace lq {

bool https_supported();

// `host` without brackets. A Client for an https:// server in a build
// without OpenSSL makes requests that fail.
httplib::Client open_client(const std::string& host, std::uint16_t port, bool https, const std::optional<std::string>& fp);

// The request failed because the server's certificate isn't the link's.
bool pin_refused(const httplib::Result& res);

// SHA-256 of a DER certificate in Crockford base32 (the link's `fp`).
std::string cert_fingerprint(const unsigned char* der, std::size_t len);

}  // namespace lq
