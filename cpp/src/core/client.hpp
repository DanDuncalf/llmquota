// The background worker: polls GET /api/quota-state, starts llmquotad when the
// API is down, and performs writes (card refresh, settings, show/hide) with
// the lazily fetched write token. The UI thread never touches the network.
#pragma once

#include <atomic>
#include <chrono>
#include <future>
#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <thread>
#include <variant>

#include "core/channel.hpp"
#include "core/model.hpp"
#include "core/service.hpp"

namespace lq {

enum class PollKind { Ready, StatePending, Offline };
struct PollOutcome {
    PollKind kind = PollKind::Offline;
    std::optional<DashboardResponse> data;
};
PollOutcome classify_quota_response(int status, std::string_view body);
bool health_says_shutting_down(int status, std::string_view body);
// Asks this target's own server (any address URL it was added under) whether
// it is in graceful shutdown right now.
bool query_server_shutting_down(const BaseUrl& base, const std::optional<std::string>& key);

std::string format_refresh_result(int status, std::optional<std::string_view> retry_after);
std::string format_write_result(std::string_view label, std::string_view ok_msg, int status,
                                std::optional<std::string_view> retry_after);
bool is_valid_card_id(std::string_view id);

namespace cmd {
struct FetchNow {};
struct RefreshCard {
    std::string card_id;
};
struct RetryService {};
struct PutSettings {
    Json patch;
};
struct SetCardShown {
    std::string card_id;
    Json body;
};
// Talk to another server from now on. A key means a remote server: it rides
// on every request as X-LLMQuota-Key, and that server is never started here.
struct SetTarget {
    BaseUrl base;
    std::optional<std::string> key;
};
struct FetchAccess {};  // this machine's GET /api/access
struct SetTls {  // HTTPS for other devices (this machine only)
    bool on;
};
struct SetLan {
    bool on = false;
};
struct ResetKey {
    std::string role;  // "read" or "admin"
};
// The port dialog's OK: keep this port, or move the daemon to it.
struct SetPort {
    std::uint16_t port;
};
struct Discover {};  // read-only local GET /api/discover
struct SelectCards {
    std::vector<std::string> shown;
    bool dismiss_only = false;
};
}  // namespace cmd
using Command = std::variant<cmd::FetchNow, cmd::RefreshCard, cmd::RetryService, cmd::PutSettings, cmd::SetCardShown,
                             cmd::SetTarget, cmd::FetchAccess, cmd::SetLan, cmd::SetTls, cmd::ResetKey, cmd::SetPort,
                             cmd::Discover, cmd::SelectCards>;

namespace ev {
struct Status {
    std::string text;
    bool ready = false;
};
struct Snapshot {
    std::shared_ptr<const DashboardResponse> data;
};
struct ActionDone {
    std::optional<std::string> card_id;  // nullopt: a settings write
    std::string message;
};
// A remote server's answer about the key: the role it grants, or its
// refusal code (key_invalid, lan_off, too_many_attempts, ...).
struct Remote {
    std::optional<std::string> role;
    std::optional<std::string> problem;
};
struct Access {
    Json data;  // GET /api/access on this machine
};
// The daemon on this machine moved port (from endpoint.json).
struct LocalBase {
    BaseUrl base;
};
// The daemon rolled off `wanted` (another program holds it) onto `port`, and
// this client is the one to show the port dialog.
struct PortPrompt {
    std::uint16_t wanted;
    std::uint16_t port;
};
// The version the server reports (nullopt from one too old to say).
struct ServerVersion {
    std::optional<std::string> version;
};
struct Discover {
    std::optional<DiscoverResponse> data;
    std::optional<std::string> error;
};
struct CardsSelected {
    bool ok = false;
    std::string message;
};
}  // namespace ev
using WorkerEvent = std::variant<ev::Status, ev::Snapshot, ev::ActionDone, ev::Remote, ev::Access, ev::LocalBase, ev::PortPrompt,
                                 ev::ServerVersion, ev::Discover, ev::CardsSelected>;

// Both ends of the worker's queues; the UI holds one, the worker another.
struct WorkerLink {
    std::shared_ptr<Channel<Command>> commands = std::make_shared<Channel<Command>>();
    std::shared_ptr<Channel<WorkerEvent>> events = std::make_shared<Channel<WorkerEvent>>();
};

struct WorkerConfig {
    BaseUrl base;
    std::optional<std::filesystem::path> daemon;
    std::optional<std::string> daemon_error;
    // The daemon's data folder, whose endpoint.json says which port the local
    // daemon serves on (unset when --base-url fixed the address).
    std::optional<std::filesystem::path> follow;
    std::function<void()> wake;
    // A remote server to talk to from the first request (its key), so the
    // daemon on this computer is never polled or started for it.
    std::optional<std::string> key;  // called after each event, to wake the UI loop
};

class Worker {
public:
    Worker(WorkerConfig config, WorkerLink link);
    ~Worker();
    Worker(const Worker&) = delete;
    Worker& operator=(const Worker&) = delete;

    // Close the command queue and wait up to `grace` for the thread to finish.
    // A thread still inside an HTTP call (a card refresh can take a minute)
    // is left to finish on its own; it owns everything it touches.
    void stop(std::chrono::milliseconds grace = std::chrono::seconds(30));

private:
    struct Shared;
    std::shared_ptr<Shared> shared_;
    std::future<void> done_;
    std::thread thread_;
};

}  // namespace lq
