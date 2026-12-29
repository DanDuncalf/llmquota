#include <doctest.h>

#include <atomic>
#include <chrono>
#include <mutex>
#include <thread>

#include <httplib.h>

#include "core/client.hpp"
#include "core/process.hpp"
#include "fixture.hpp"

using namespace lq;
using namespace std::chrono_literals;

TEST_CASE("classify_quota_response handles every state") {
    auto ready = classify_quota_response(200, test::kFixture);
    REQUIRE(ready.kind == PollKind::Ready);
    CHECK(ready.data->state.buckets.size() == 7);
    CHECK(ready.data->cards.size() == 3);
    CHECK(classify_quota_response(503, R"({"error":"state_unavailable"})").kind == PollKind::StatePending);
    CHECK(classify_quota_response(200, "<html>bad</html>").kind == PollKind::Offline);
    CHECK(classify_quota_response(500, "{}").kind == PollKind::Offline);
    auto empty = classify_quota_response(200, "{}");
    REQUIRE(empty.kind == PollKind::Ready);
    CHECK(empty.data->state.buckets.empty());
}

TEST_CASE("health shutdown flag parsing") {
    CHECK(health_says_shutting_down(200, R"({"ok":true,"shutting_down":true})"));
    CHECK_FALSE(health_says_shutting_down(200, R"({"ok":true})"));
    CHECK_FALSE(health_says_shutting_down(200, R"({"ok":true,"shutting_down":false})"));
    CHECK_FALSE(health_says_shutting_down(503, R"({"ok":true,"shutting_down":true})"));
    CHECK_FALSE(health_says_shutting_down(200, "not json"));
}

TEST_CASE("refresh and write messages") {
    CHECK(format_refresh_result(200, std::nullopt) == "refreshed");
    CHECK(format_refresh_result(429, "8") == "refresh rate limited - retry in 8s");
    CHECK(format_refresh_result(429, "7.2") == "refresh rate limited - retry in 8s");
    CHECK(format_refresh_result(429, std::nullopt) == "refresh rate limited - retry shortly");
    CHECK(format_refresh_result(409, std::nullopt) == "refresh rejected: snapshot is mock data (HTTP 409)");
    CHECK(format_refresh_result(0, std::nullopt) == "refresh failed - API unreachable");
    CHECK(format_refresh_result(403, std::nullopt) == "refresh failed (HTTP 403)");

    CHECK(format_write_result("settings update", "Settings updated", 200, std::nullopt) == "Settings updated");
    CHECK(format_write_result("card update", "ok", 201, std::nullopt) == "ok");
    CHECK(format_write_result("settings update", "x", 400, std::nullopt) == "settings update rejected (HTTP 400)");
    CHECK(format_write_result("settings update", "x", 401, std::nullopt) == "settings update unauthorized (HTTP 401)");
    CHECK(format_write_result("settings update", "x", 409, std::nullopt) == "settings update conflict (HTTP 409)");
    CHECK(format_write_result("settings update", "x", 429, "4.1") == "settings update rate limited - retry in 5s");
    CHECK(format_write_result("settings update", "x", 0, std::nullopt) == "settings update failed - API unreachable");
    CHECK(format_write_result("card update", "ok", 302, std::nullopt) == "card update failed (HTTP 302)");

    CHECK(is_valid_card_id("deepseek"));
    CHECK(is_valid_card_id("gemini-app"));
    CHECK(is_valid_card_id("z_ai_1"));
    CHECK_FALSE(is_valid_card_id(""));
    CHECK_FALSE(is_valid_card_id("../evil"));
    CHECK_FALSE(is_valid_card_id("a/b"));
    CHECK_FALSE(is_valid_card_id("DeepSeek"));
    CHECK_FALSE(is_valid_card_id("-bad"));
}

namespace {
template <class Pred>
WorkerEvent recv_until(Channel<WorkerEvent>& rx, Pred pred) {
    const auto deadline = std::chrono::steady_clock::now() + 8s;
    while (std::chrono::steady_clock::now() < deadline) {
        std::optional<WorkerEvent> e;
        if (rx.pop_for(250ms, e) == Channel<WorkerEvent>::Wait::Item && pred(*e)) return std::move(*e);
    }
    FAIL("timed out waiting for a worker event");
    return {};
}

bool is_snapshot_or_done(const WorkerEvent& e) {
    return std::holds_alternative<ev::Snapshot>(e) || std::holds_alternative<ev::ActionDone>(e);
}

BaseUrl loopback(int port) { return *validate_base_url("http://127.0.0.1:" + std::to_string(port)).value; }
}  // namespace

TEST_CASE("offline worker reports the missing daemon and stops when closed") {
    WorkerLink link;
    // Port 1 refuses at once; no daemon means nothing is ever started.
    Worker worker({loopback(1), std::nullopt, "no daemon configured", {}}, link);
    auto e = recv_until(*link.events, [](const WorkerEvent& e) { return std::holds_alternative<ev::Status>(e); });
    CHECK(std::get<ev::Status>(e).text == "no daemon configured");
    CHECK_FALSE(std::get<ev::Status>(e).ready);
    worker.stop();
    CHECK(link.commands->closed());
}

TEST_CASE("a worker started on a remote server never starts the daemon here") {
    WorkerLink link;
    WorkerConfig wc{loopback(1), std::filesystem::path("/nonexistent/llmquotad"), std::nullopt, {}};
    wc.key = "KEY1";
    Worker worker(std::move(wc), link);
    auto e = recv_until(*link.events, [](const WorkerEvent& e) { return std::holds_alternative<ev::Status>(e); });
    CHECK(std::get<ev::Status>(e).text.starts_with("Can't reach http://127.0.0.1:1"));
    worker.stop();
}

TEST_CASE("writes: lazy token, one retry on 401, no Origin, snapshot before reply") {
    httplib::Server srv;
    std::atomic<int> session_calls{0}, settings_calls{0};
    std::mutex mu;
    std::vector<std::pair<std::string, httplib::Headers>> seen;
    auto record = [&](const httplib::Request& req) {
        std::lock_guard lock(mu);
        seen.emplace_back(req.method + " " + req.path, req.headers);
    };
    srv.Get("/api/quota-state", [&](const httplib::Request& req, httplib::Response& res) {
        record(req);
        CHECK(req.get_param_value("format") == "json");
        res.set_content("{}", "application/json");
    });
    srv.Get("/api/session", [&](const httplib::Request& req, httplib::Response& res) {
        record(req);
        const int n = session_calls++;
        res.set_content(n == 0 ? R"({"token":"tok-1"})" : R"({"token":"tok-2"})", "application/json");
    });
    srv.Put("/api/settings", [&](const httplib::Request& req, httplib::Response& res) {
        record(req);
        const int n = settings_calls++;
        if (n == 0) {
            CHECK(req.get_header_value("Authorization") == "Bearer tok-1");
            res.status = 401;
        } else if (n == 1) {
            CHECK(req.get_header_value("Authorization") == "Bearer tok-2");
            CHECK(Json::parse(req.body) == Json{{"view_seconds", 3600}});
            res.set_content(R"({"ok":true})", "application/json");
        } else {
            res.status = 429;
            res.set_header("Retry-After", "5");
        }
    });
    srv.Put("/api/cards/deepseek", [&](const httplib::Request& req, httplib::Response& res) {
        record(req);
        CHECK(req.get_header_value("Authorization") == "Bearer tok-2");
        res.set_content(R"({"ok":true})", "application/json");
    });
    srv.Post("/api/cards/deepseek/refresh", [&](const httplib::Request& req, httplib::Response& res) {
        record(req);
        res.status = 429;
        res.set_header("Retry-After", "3");
    });
    const int port = srv.bind_to_any_port("127.0.0.1");
    std::thread server([&] { srv.listen_after_bind(); });
    srv.wait_until_ready();

    {
        WorkerLink link;
        Worker worker({loopback(port), std::nullopt, std::nullopt, {}}, link);
        recv_until(*link.events, [](const WorkerEvent& e) { return std::holds_alternative<ev::Snapshot>(e); });

        link.commands->push(cmd::PutSettings{Json{{"view_seconds", 3600}}});
        CHECK(std::holds_alternative<ev::Snapshot>(recv_until(*link.events, is_snapshot_or_done)));
        auto done = std::get<ev::ActionDone>(recv_until(*link.events, is_snapshot_or_done));
        CHECK_FALSE(done.card_id);
        CHECK(done.message == "Settings updated");

        link.commands->push(cmd::SetCardShown{"deepseek", Json{{"id", "deepseek"}, {"shown", false}}});
        CHECK(std::holds_alternative<ev::Snapshot>(recv_until(*link.events, is_snapshot_or_done)));
        done = std::get<ev::ActionDone>(recv_until(*link.events, is_snapshot_or_done));
        CHECK(done.card_id == "deepseek");
        CHECK(done.message == "deepseek: hidden");

        link.commands->push(cmd::PutSettings{Json{{"view_seconds", 900}}});
        done = std::get<ev::ActionDone>(recv_until(*link.events, [](const WorkerEvent& e) {
            return std::holds_alternative<ev::ActionDone>(e);
        }));
        CHECK(done.message == "settings update rate limited - retry in 5s");

        link.commands->push(cmd::RefreshCard{"deepseek"});
        done = std::get<ev::ActionDone>(recv_until(*link.events, [](const WorkerEvent& e) {
            return std::holds_alternative<ev::ActionDone>(e);
        }));
        CHECK(done.message == "deepseek: refresh rate limited - retry in 3s");

        link.commands->push(cmd::RefreshCard{"../evil"});
        done = std::get<ev::ActionDone>(recv_until(*link.events, [](const WorkerEvent& e) {
            return std::holds_alternative<ev::ActionDone>(e);
        }));
        CHECK(done.message == "../evil: invalid card id");
    }
    srv.stop();
    server.join();

    std::lock_guard lock(mu);
    CHECK(session_calls == 2);
    for (const auto& [line, headers] : seen) {
        INFO(line);
        CHECK(headers.find("Origin") == headers.end());
        CHECK(headers.find("Host")->second == "127.0.0.1:" + std::to_string(port));
    }
}

#ifndef _WIN32
TEST_CASE("run_capture returns stdout of a successful run") {
    CHECK(run_capture("/bin/sh", {"-c", "printf hello"}, 2s) == "hello");
    CHECK_FALSE(run_capture("/bin/sh", {"-c", "exit 3"}, 2s));
    CHECK_FALSE(run_capture("/bin/sh", {"-c", "sleep 5"}, 200ms));
    CHECK_FALSE(run_capture("/nonexistent/program", {}, 1s));
    std::string err;
    CHECK(spawn_detached("/bin/sh", {"-c", "exit 0"}, &err));
    CHECK_FALSE(spawn_detached("/nonexistent/program", {}, &err));
}
#else
TEST_CASE("Windows argument quoting") {
    CHECK(quote_windows_arg(L"plain") == L"plain");
    CHECK(quote_windows_arg(L"") == L"\"\"");
    CHECK(quote_windows_arg(L"a b") == L"\"a b\"");
    CHECK(quote_windows_arg(L"C:\\Program Files\\x\\") == L"\"C:\\Program Files\\x\\\\\"");
    CHECK(quote_windows_arg(L"say \"hi\"") == L"\"say \\\"hi\\\"\"");
}
#endif
