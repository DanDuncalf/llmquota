#include "core/client.hpp"

#include <chrono>
#include <cmath>
#include <format>
#include <vector>

#include <httplib.h>
#include <nlohmann/json.hpp>

#include "core/https.hpp"

#include "core/link.hpp"

namespace lq {

PollOutcome classify_quota_response(int status, std::string_view body) {
    if (status == 503) return {PollKind::StatePending, std::nullopt};
    if (status != 200) return {PollKind::Offline, std::nullopt};
    auto d = parse_dashboard(body);
    if (!d) return {PollKind::Offline, std::nullopt};
    return {PollKind::Ready, std::move(d)};
}

namespace {
std::string format_retry_after(std::string_view prefix, std::optional<std::string_view> retry_after) {
    if (retry_after) {
        try {
            const double s = std::stod(std::string(*retry_after));
            if (std::isfinite(s) && s > 0.0)
                return std::format("{} rate limited - retry in {}s", prefix, static_cast<long long>(std::ceil(s)));
        } catch (...) {
        }
    }
    return std::format("{} rate limited - retry shortly", prefix);
}
}  // namespace

std::string format_refresh_result(int status, std::optional<std::string_view> retry_after) {
    switch (status) {
        case 200: return "refreshed";
        case 401: return "refresh unauthorized (HTTP 401)";
        case 409: return "refresh rejected: snapshot is mock data (HTTP 409)";
        case 429: return format_retry_after("refresh", retry_after);
        case 0: return "refresh failed - API unreachable";
        default: return std::format("refresh failed (HTTP {})", status);
    }
}

std::string format_write_result(std::string_view label, std::string_view ok_msg, int status,
                                std::optional<std::string_view> retry_after) {
    if (status >= 200 && status <= 299) return std::string(ok_msg);
    switch (status) {
        case 400: return std::format("{} rejected (HTTP 400)", label);
        case 401: return std::format("{} unauthorized (HTTP 401)", label);
        case 409: return std::format("{} conflict (HTTP 409)", label);
        case 429: return format_retry_after(label, retry_after);
        case 0: return std::format("{} failed - API unreachable", label);
        default: return std::format("{} failed (HTTP {})", label, status);
    }
}

bool is_valid_card_id(std::string_view id) {
    auto lower_or_digit = [](char c) { return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9'); };
    if (id.empty() || id.size() > 64 || !lower_or_digit(id.front())) return false;
    for (char c : id.substr(1))
        if (!lower_or_digit(c) && c != '-' && c != '_') return false;
    return true;
}

namespace {
using namespace std::chrono;
using Clock = steady_clock;

constexpr const char* kVersionHeader = "x-llmquota-version";

struct HttpResult {
    int status = 0;  // 0: transport failure
    std::string body;
    std::optional<std::string> retry_after;
    std::optional<std::string> version;  // the server's, from x-llmquota-version
};

// One client per call: plain HTTP on loopback, never following redirects
// (they would carry the Authorization header elsewhere) and never sending
// an Origin header (the API's origin guard admits requests without one).
class Http {
public:
    explicit Http(const BaseUrl& base) : base_(base) {}

    void retarget(const BaseUrl& base, std::optional<std::string> key) {
        base_ = base;
        key_ = std::move(key);
    }
    const std::optional<std::string>& key() const { return key_; }
    const BaseUrl& base() const { return base_; }

    HttpResult get(const std::string& path, seconds read_timeout) const {
        auto cli = client(read_timeout);
        httplib::Headers headers{{"Accept", "application/json"}};
        if (key_) headers.emplace(kKeyHeader, *key_);
        return result(cli.Get(path, headers));
    }

    // A remote server takes its key instead of the local write token.
    HttpResult send(std::string_view method, const std::string& path, const std::string& token, const std::string& body,
                    seconds read_timeout) const {
        auto cli = client(read_timeout);
        const httplib::Headers headers = key_ ? httplib::Headers{{kKeyHeader, *key_}, {"Accept", "application/json"}}
                                              : httplib::Headers{{"Authorization", "Bearer " + token}, {"Accept", "application/json"}};
        return result(method == "PUT" ? cli.Put(path, headers, body, "application/json")
                                      : cli.Post(path, headers, body, "application/json"));
    }

private:
    httplib::Client client(seconds read_timeout) const {
        httplib::Client cli = open_client(base_.host, base_.port, base_.https, base_.fp);
        cli.set_connection_timeout(2, 0);
        cli.set_read_timeout(static_cast<time_t>(read_timeout.count()), 0);
        cli.set_write_timeout(5, 0);
        cli.set_follow_location(false);
        cli.set_keep_alive(false);
        return cli;
    }

    static HttpResult result(const httplib::Result& res) {
        // A certificate other than the link's reads as a refusal (495, as
        // nginx calls a certificate error), so the window asks for a new link.
        if (pin_refused(res)) return {495, R"({"error":"cert_mismatch"})", std::nullopt, std::nullopt};
        if (!res) return {};
        HttpResult r{res->status, res->body, std::nullopt, std::nullopt};
        if (res->has_header("Retry-After")) r.retry_after = res->get_header_value("Retry-After");
        if (res->has_header(kVersionHeader)) r.version = res->get_header_value(kVersionHeader);
        return r;
    }

    BaseUrl base_;
    std::optional<std::string> key_;
};

constexpr seconds kPollTimeout{15};
constexpr seconds kWriteTimeout{60};  // a card refresh scrapes the provider first

class Session {
public:
    explicit Session(const Http& http) : http_(http) {}

    void reset() { token_.reset(); }

    // Authorized write; on 401 fetch a fresh token once and retry once.
    std::optional<HttpResult> call(std::string_view method, const std::string& path, const std::string& body) {
        if (http_.key()) return http_.send(method, path, "", body, kWriteTimeout);
        if (!token_) token_ = fetch_token();
        if (!token_) return std::nullopt;
        HttpResult r = http_.send(method, path, *token_, body, kWriteTimeout);
        if (r.status == 401) {
            token_ = fetch_token();
            if (token_) {
                r = http_.send(method, path, *token_, body, kWriteTimeout);
                if (r.status == 401) token_.reset();
            }
        }
        return r;
    }

private:
    std::optional<std::string> fetch_token() const {
        const HttpResult r = http_.get("/api/session", kPollTimeout);
        if (r.status != 200) return std::nullopt;
        const Json j = Json::parse(r.body, nullptr, false);
        if (!j.is_object() || !j.contains("token") || !j["token"].is_string()) return std::nullopt;
        std::string t = j["token"].get<std::string>();
        const auto b = t.find_first_not_of(" \t\r\n"), e = t.find_last_not_of(" \t\r\n");
        if (b == std::string::npos) return std::nullopt;
        return t.substr(b, e - b + 1);
    }

    const Http& http_;
    std::optional<std::string> token_;  // in memory only: never logged or shown
};

constexpr const char* kNoToken = "could not read /api/session token";

std::string refresh_card(Session& s, const std::string& id) {
    if (!is_valid_card_id(id)) return id + ": invalid card id";
    auto r = s.call("POST", "/api/cards/" + id + "/refresh", "{}");
    if (!r) return id + ": " + kNoToken;
    return id + ": " + format_refresh_result(r->status, r->retry_after);
}

std::pair<bool, std::string> put_settings(Session& s, const Json& patch) {
    auto r = s.call("PUT", "/api/settings", patch.dump());
    if (!r) return {false, std::string("settings update: ") + kNoToken};
    const bool ok = r->status >= 200 && r->status <= 299;
    return {ok, format_write_result("settings update", "Settings updated", r->status, r->retry_after)};
}

std::pair<bool, std::string> set_card_shown(Session& s, const std::string& id, const Json& body) {
    if (!is_valid_card_id(id)) return {false, id + ": invalid card id"};
    const char* verb = "updated";
    if (auto it = body.find("shown"); it != body.end() && it->is_boolean()) verb = it->get<bool>() ? "shown" : "hidden";
    auto r = s.call("PUT", "/api/cards/" + id, body.dump());
    if (!r) return {false, id + ": " + kNoToken};
    const bool ok = r->status >= 200 && r->status <= 299;
    if (ok) return {true, id + ": " + verb};
    return {false, id + ": " + format_write_result("card update", "", r->status, r->retry_after)};
}
}  // namespace

namespace {
void run_worker(const WorkerConfig& config_, const WorkerLink& link_);

// The error code in a remote server's refusal (401, 403 or 429).
std::optional<std::string> refusal_code(int status, const std::string& body) {
    const bool tls_required = status == 400 && body.find("tls_required") != std::string::npos;
    if (status != 401 && status != 403 && status != 429 && status != 495 && !tls_required) return std::nullopt;
    const Json j = Json::parse(body, nullptr, false);
    if (j.is_object() && j.contains("error") && j["error"].is_string()) return j["error"].get<std::string>();
    return std::format("HTTP {}", status);
}
}  // namespace

struct Worker::Shared {
    WorkerConfig config;
    WorkerLink link;
    std::promise<void> done;
};

Worker::Worker(WorkerConfig config, WorkerLink link)
    : shared_(std::make_shared<Shared>(Shared{std::move(config), std::move(link), {}})),
      done_(shared_->done.get_future()) {
    thread_ = std::thread([s = shared_] {
        run_worker(s->config, s->link);
        s->done.set_value();
    });
}

Worker::~Worker() { stop(); }

void Worker::stop(std::chrono::milliseconds grace) {
    shared_->link.commands->close();
    if (!thread_.joinable()) return;
    if (done_.wait_for(grace) == std::future_status::ready)
        thread_.join();
    else
        thread_.detach();
}

namespace {
void run_worker(const WorkerConfig& config_, const WorkerLink& link_) {
    Http http(config_.base);
    if (config_.key) http.retarget(config_.base, config_.key);
    Session session(http);
    bool role_known = false;
    std::optional<std::uint64_t> last_spawn_ms, first_spawn_ms;
    std::optional<std::string> last_status;
    std::optional<std::string> server_version;
    std::vector<ev::ActionDone> pending_actions;
    auto next_poll = Clock::now();
    bool port_checked = false;

    auto emit = [&](WorkerEvent e) {
        const bool ok = link_.events->push(std::move(e));
        if (ok && config_.wake) config_.wake();
        return ok;
    };
    auto send_status = [&](std::string text, bool ready) {
        if (last_status == text) return true;
        last_status = text;
        return emit(ev::Status{std::move(text), ready});
    };

    for (;;) {
        const auto until = duration_cast<milliseconds>(next_poll - Clock::now());
        const auto wait = std::clamp(until, milliseconds(0), milliseconds(250));
        std::optional<Command> first;
        const auto got = link_.commands->pop_for(wait, first);
        if (got == Channel<Command>::Wait::Closed) return;
        if (first) {
            std::vector<Command> batch;
            batch.push_back(std::move(*first));
            for (auto& c : link_.commands->drain()) batch.push_back(std::move(c));
            for (auto& c : batch) {
                bool alive = true;
                std::visit(
                    [&](auto& v) {
                        using T = std::decay_t<decltype(v)>;
                        if constexpr (std::is_same_v<T, cmd::FetchNow>) {
                            last_status.reset();
                            next_poll = Clock::now();
                        } else if constexpr (std::is_same_v<T, cmd::RetryService>) {
                            last_spawn_ms.reset();
                            last_status.reset();
                            next_poll = Clock::now();
                        } else if constexpr (std::is_same_v<T, cmd::RefreshCard>) {
                            std::string msg = refresh_card(session, v.card_id);
                            alive = emit(ev::ActionDone{v.card_id, std::move(msg)});
                            next_poll = Clock::now();
                        } else if constexpr (std::is_same_v<T, cmd::PutSettings>) {
                            auto [ok, msg] = put_settings(session, v.patch);
                            // On success the reply waits for the reloaded snapshot,
                            // so the UI never re-enables controls on stale state.
                            if (ok) {
                                pending_actions.push_back(ev::ActionDone{std::nullopt, std::move(msg)});
                                next_poll = Clock::now();
                            } else {
                                alive = emit(ev::ActionDone{std::nullopt, std::move(msg)});
                            }
                        } else if constexpr (std::is_same_v<T, cmd::SetTarget>) {
                            http.retarget(v.base, v.key);
                            session.reset();
                            role_known = false;
                            last_spawn_ms.reset();
                            first_spawn_ms.reset();
                            last_status.reset();
                            next_poll = Clock::now();
                        } else if constexpr (std::is_same_v<T, cmd::FetchAccess>) {
                            const HttpResult r = http.get("/api/access", kPollTimeout);
                            Json j = Json::parse(r.body, nullptr, false);
                            if (r.status == 200 && j.is_object()) alive = emit(ev::Access{std::move(j)});
                        } else if constexpr (std::is_same_v<T, cmd::Discover>) {
                            if (http.key()) {
                                alive = emit(ev::Discover{std::nullopt, "discovery is local-only"});
                            } else {
                                const HttpResult r = http.get("/api/discover", kPollTimeout);
                                if (r.status == 200) {
                                    if (auto parsed = parse_discover(r.body))
                                        alive = emit(ev::Discover{std::move(*parsed), std::nullopt});
                                    else
                                        alive = emit(ev::Discover{std::nullopt, "invalid discovery response"});
                                } else {
                                    alive = emit(ev::Discover{std::nullopt, std::format("discovery failed (HTTP {})", r.status)});
                                }
                            }
                        } else if constexpr (std::is_same_v<T, cmd::SelectCards>) {
                            if (http.key()) {
                                alive = emit(ev::CardsSelected{false, "card selection is local-only"});
                            } else {
                                Json body = v.dismiss_only ? Json{{"dismiss_only", true}} : Json{{"shown", v.shown}};
                                const auto r = session.call("POST", "/api/cards/select", body.dump());
                                if (!r) {
                                    alive = emit(ev::CardsSelected{false, std::string("card selection: ") + kNoToken});
                                } else if (r->status >= 200 && r->status < 300) {
                                    if (!v.dismiss_only) next_poll = Clock::now();
                                    alive = emit(ev::CardsSelected{
                                        true, v.dismiss_only ? std::string{} : std::format("Updated cards ({} shown)", v.shown.size())});
                                } else {
                                    alive = emit(ev::CardsSelected{false, format_write_result("card selection", "", r->status, r->retry_after)});
                                }
                            }
                        } else if constexpr (std::is_same_v<T, cmd::SetLan> || std::is_same_v<T, cmd::SetTls> ||
                                             std::is_same_v<T, cmd::ResetKey>) {
                            std::optional<HttpResult> r;
                            std::string label, ok_msg;
                            if constexpr (std::is_same_v<T, cmd::SetLan>) {
                                r = session.call("PUT", "/api/access", Json{{"lan", v.on}}.dump());
                                label = "LAN connections";
                                ok_msg = "LAN connections updated";
                            } else if constexpr (std::is_same_v<T, cmd::SetTls>) {
                                r = session.call("PUT", "/api/access", Json{{"tls", v.on}}.dump());
                                label = "HTTPS";
                                ok_msg = "HTTPS updated: share the new links";
                            } else {
                                r = session.call("POST", "/api/access/reset", Json{{"key", v.role}}.dump());
                                label = "key reset";
                                ok_msg = "Key reset: share the new link";
                            }
                            std::string msg = r ? format_write_result(label, ok_msg, r->status, r->retry_after) : label + ": " + kNoToken;
                            const HttpResult a = http.get("/api/access", kPollTimeout);
                            Json j = Json::parse(a.body, nullptr, false);
                            if (a.status == 200 && j.is_object()) emit(ev::Access{std::move(j)});
                            alive = emit(ev::ActionDone{std::nullopt, std::move(msg)});
                        } else if constexpr (std::is_same_v<T, cmd::SetPort>) {
                            const auto r = session.call("PUT", "/api/access", Json{{"port", v.port}}.dump());
                            std::string msg;
                            if (!r)
                                msg = std::string("Port: ") + kNoToken;
                            else if (r->status == 200)
                                msg = v.port == http.base().port ? std::format("Keeping port {}", v.port) : std::format("llmquota now uses port {}", v.port);
                            else if (r->status == 409)
                                msg = std::format("Port {} is in use by another program", v.port);
                            else
                                msg = format_write_result("Port", "Port saved", r->status, r->retry_after);
                            next_poll = Clock::now() + milliseconds(1500);
                            alive = emit(ev::ActionDone{std::nullopt, std::move(msg)});
                        } else if constexpr (std::is_same_v<T, cmd::SetCardShown>) {
                            auto [ok, msg] = set_card_shown(session, v.card_id, v.body);
                            if (ok) {
                                pending_actions.push_back(ev::ActionDone{v.card_id, std::move(msg)});
                                next_poll = Clock::now();
                            } else {
                                alive = emit(ev::ActionDone{v.card_id, std::move(msg)});
                            }
                        }
                    },
                    c);
                if (!alive) return;
            }
        }
        if (Clock::now() < next_poll) continue;
        // The local daemon says in endpoint.json which port it serves on.
        if (config_.follow && !http.key()) {
            if (auto p = endpoint_port(*config_.follow); p && *p != http.base().port) {
                const BaseUrl moved = with_port(http.base(), *p);
                http.retarget(moved, std::nullopt);
                session.reset();
                last_status.reset();
                if (!emit(ev::LocalBase{moved})) return;
            }
        }

        const HttpResult res = http.get("/api/quota-state?format=json", kPollTimeout);
        // The server's version, for the title: sent when it changes (a new
        // server, or the same one updated).
        if (res.status != 0 && res.version != server_version) {
            server_version = res.version;
            if (!emit(ev::ServerVersion{server_version})) return;
        }
        if (http.key()) {
            if (auto problem = refusal_code(res.status, res.body)) {
                role_known = false;
                if (!emit(ev::Remote{std::nullopt, problem})) return;
                if (!send_status(key_problem_message(*problem, "The server"), false)) return;
                // Don't hammer a server that refuses this key: retry in 5 minutes or on Retry.
                next_poll = Clock::now() + minutes(5);
                continue;
            }
            if (res.status == 200 && !role_known) {
                const HttpResult a = http.get("/api/access", kPollTimeout);
                const Json j = Json::parse(a.body, nullptr, false);
                std::optional<std::string> role;
                if (a.status == 200 && j.is_object() && j.contains("role") && j["role"].is_string()) role = j["role"].get<std::string>();
                role_known = true;
                if (!emit(ev::Remote{role, std::nullopt})) return;
            }
        }
        PollOutcome outcome = classify_quota_response(res.status, res.body);
        seconds delay{2};
        switch (outcome.kind) {
            case PollKind::Ready:
                last_spawn_ms.reset();
                first_spawn_ms.reset();
                if (!emit(ev::Snapshot{std::make_shared<const DashboardResponse>(std::move(*outcome.data))})) return;
                // Once per run: did the local daemon roll off a busy port?
                if (!http.key() && !port_checked) {
                    port_checked = true;
                    const HttpResult a = http.get("/api/access?claim=1", kPollTimeout);
                    const Json j = Json::parse(a.body, nullptr, false);
                    const auto num = [&](const char* k) -> std::optional<std::uint16_t> {
                        if (!j.contains(k) || !j[k].is_number_unsigned() || j[k].get<std::uint64_t>() > 65535) return std::nullopt;
                        return static_cast<std::uint16_t>(j[k].get<std::uint64_t>());
                    };
                    if (a.status == 200 && j.is_object() && j.value("port_prompt", false))
                        if (auto w = num("port_wanted"), p = num("port"); w && p)
                            if (!emit(ev::PortPrompt{*w, *p})) return;
                }
                if (!send_status(std::format("Connected ({})", http.base().url), true)) return;
                delay = seconds(15);
                break;
            case PollKind::StatePending:
                if (!send_status("API up - waiting for scraper first snapshot (state.json) ...", false)) return;
                delay = seconds(3);
                break;
            case PollKind::Offline: {
                std::string text;
                if (res.status == 200) {
                    text = "API returned an unreadable quota snapshot - retrying";
                } else if (res.status != 0) {
                    text = std::format("API responded HTTP {} - retrying", res.status);
                } else if (http.key()) {
                    // A remote server is never started from here.
                    text = std::format("Can't reach {}. It may be off, or its LAN connections are off.", http.base().url);
                } else if (should_spawn(false, last_spawn_ms, now_ms())) {
                    if (config_.daemon) {
                        const auto now = now_ms();
                        last_spawn_ms = now;
                        std::string err;
                        if (launch_daemon(*config_.daemon, &err)) {
                            if (!first_spawn_ms) first_spawn_ms = now;
                            text = "Started " + config_.daemon->string();
                        } else {
                            text = "Could not launch " + config_.daemon->string() + ": " + err;
                        }
                    } else {
                        text = config_.daemon_error.value_or(
                            "API offline - llmquotad not found (pass --daemon or set LLMQUOTAD)");
                    }
                } else if (first_spawn_ms && now_ms() - *first_spawn_ms > 45'000) {
                    text = std::format("Service did not answer on {} after 45s - check the newest llmquotad log in the data folder",
                                       http.base().url);
                } else {
                    text = std::format("Waiting for llmquota API on {} ...", http.base().url);
                }
                if (!send_status(std::move(text), false)) return;
                delay = seconds(2);
                break;
            }
        }
        for (auto& a : pending_actions)
            if (!emit(std::move(a))) return;
        pending_actions.clear();
        next_poll = Clock::now() + delay;
    }
}

}  // namespace

}  // namespace lq

namespace lq {

bool health_says_shutting_down(int status, std::string_view body) {
    if (status != 200) return false;
    const auto j = nlohmann::json::parse(body, nullptr, false);
    return j.is_object() && j.value("shutting_down", false);
}

bool query_server_shutting_down(const BaseUrl& base, const std::optional<std::string>& key) {
    Http http(base);
    http.retarget(base, key);
    const HttpResult r = http.get("/api/health", seconds(1));
    return health_says_shutting_down(r.status, r.body);
}

}  // namespace lq
