#include "core/https.hpp"

#include <algorithm>
#include <cctype>

#ifdef CPPHTTPLIB_OPENSSL_SUPPORT
#include <openssl/evp.h>
#include <openssl/ssl.h>
#include <openssl/x509.h>
#endif

namespace lq {

bool https_supported() {
#ifdef CPPHTTPLIB_OPENSSL_SUPPORT
    return true;
#else
    return false;
#endif
}

namespace {
// As rust/core/src/access.rs b32_encode: the number in base32, so the
// padding bits go in front (a 256-bit hash is 52 digits, the first < 16).
std::string base32(const unsigned char* data, std::size_t len) {
    static constexpr char kAlpha[] = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    std::string out;
    unsigned buffer = 0;
    int bits = static_cast<int>((5 - (len * 8) % 5) % 5);  // zero bits in front
    for (std::size_t i = 0; i < len; ++i) {
        buffer = (buffer << 8) | data[i];
        bits += 8;
        while (bits >= 5) {
            out += kAlpha[(buffer >> (bits - 5)) & 31];
            bits -= 5;
        }
    }
    return out;
}
}  // namespace

std::string cert_fingerprint(const unsigned char* der, std::size_t len) {
#ifdef CPPHTTPLIB_OPENSSL_SUPPORT
    unsigned char md[EVP_MAX_MD_SIZE];
    unsigned int md_len = 0;
    if (EVP_Digest(der, len, md, &md_len, EVP_sha256(), nullptr) != 1) return {};
    return base32(md, md_len);
#else
    (void)der;
    (void)len;
    (void)&base32;
    return {};
#endif
}

httplib::Client open_client(const std::string& host, std::uint16_t port, bool https, const std::optional<std::string>& fp) {
    const std::string h = host.find(':') != std::string::npos ? "[" + host + "]" : host;
    httplib::Client cli((https ? "https://" : "http://") + h + ":" + std::to_string(port));
#ifdef CPPHTTPLIB_OPENSSL_SUPPORT
    if (https) {
        std::string want = fp.value_or("");
        std::transform(want.begin(), want.end(), want.begin(), [](unsigned char c) { return char(std::toupper(c)); });
        cli.set_session_verifier([want](httplib::tls::session_t session) {
            auto* ssl = static_cast<SSL*>(session);
            X509* cert = ssl ? SSL_get1_peer_certificate(ssl) : nullptr;
            if (!cert || want.empty()) {
                if (cert) X509_free(cert);
                return httplib::SSLVerifierResponse::CertificateRejected;
            }
            unsigned char* der = nullptr;
            const int n = i2d_X509(cert, &der);
            X509_free(cert);
            if (n <= 0) return httplib::SSLVerifierResponse::CertificateRejected;
            const std::string got = cert_fingerprint(der, static_cast<std::size_t>(n));
            OPENSSL_free(der);
            return got == want ? httplib::SSLVerifierResponse::CertificateAccepted : httplib::SSLVerifierResponse::CertificateRejected;
        });
    }
#else
    (void)fp;
#endif
    return cli;
}

bool pin_refused(const httplib::Result& res) {
    return !res && res.error() == httplib::Error::SSLServerVerification;
}

}  // namespace lq
