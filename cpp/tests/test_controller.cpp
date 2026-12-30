#include <doctest.h>

#include "core/controller.hpp"
#include "fixture.hpp"

using namespace lq;

TEST_CASE("controller: refresh unlocks, settings writes wait for the snapshot") {
    WorkerLink link;
    Controller app(link, std::nullopt);

    CHECK(app.send(cmd::FetchNow{}));
    CHECK(app.refreshing());
    link.events->push(ev::Status{"API up - waiting...", false});
    app.drain_events();
    CHECK_FALSE(app.refreshing());

    CHECK(app.send(cmd::PutSettings{Json{{"refresh_seconds", 60}}}));
    CHECK(app.settings_pending());
    CHECK_FALSE(app.send(cmd::PutSettings{Json{{"refresh_seconds", 120}}}));
    CHECK(link.commands->drain().size() == 2);  // FetchNow + the first PutSettings

    link.events->push(ev::Snapshot{std::make_shared<const DashboardResponse>(*parse_dashboard(test::kFixture))});
    app.drain_events();
    REQUIRE(app.snapshot());
    CHECK(app.groups().size() == 3);
    CHECK(app.settings_pending());
    CHECK(app.seconds_since_fetch().has_value());

    link.events->push(ev::ActionDone{std::nullopt, "Settings updated"});
    app.drain_events();
    CHECK_FALSE(app.settings_pending());
    CHECK(app.notice() == "Settings updated");

    CHECK(app.send(cmd::RefreshCard{"claude"}));
    CHECK(app.card_busy("claude"));
    CHECK_FALSE(app.send(cmd::RefreshCard{"claude"}));
    link.events->push(ev::ActionDone{"claude", "claude: refreshed"});
    app.drain_events();
    CHECK_FALSE(app.card_busy("claude"));

    // A closed worker never leaves a command marked as in flight.
    link.commands->close();
    CHECK_FALSE(app.send(cmd::RefreshCard{"gemini"}));
    CHECK_FALSE(app.card_busy("gemini"));
}

TEST_CASE("controller: sorting and drag-and-drop order") {
    WorkerLink link;
    Controller app(link, std::nullopt);
    link.events->push(ev::Snapshot{std::make_shared<const DashboardResponse>(*parse_dashboard(test::kFixture))});
    app.drain_events();
    auto keys = [&] {
        std::vector<std::string> out;
        for (const auto& g : app.groups()) out.push_back(g.key);
        return out;
    };
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com", "orphan:"});
    app.move_card("gemini:a@example.com", "claude:");
    CHECK(app.sort_mode() == SortMode::Custom);
    CHECK(keys() == std::vector<std::string>{"gemini:a@example.com", "claude:", "orphan:"});
    app.set_sort_mode(SortMode::Alpha);
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com", "orphan:"});
    app.toggle_sort_reversed();
    CHECK(app.sort_reversed());
    // Reversing flips live cards while keeping unavailable cards at the bottom.
    CHECK(keys() == std::vector<std::string>{"gemini:a@example.com", "claude:", "orphan:"});
    // Dropping a card switches to custom order and resets reversal.
    app.move_card("claude:", "gemini:a@example.com");
    CHECK(app.sort_mode() == SortMode::Custom);
    CHECK_FALSE(app.sort_reversed());
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com", "orphan:"});
    // Reversing in custom mode flips live cards and keeps unavailable pinned at the bottom.
    app.toggle_sort_reversed();
    CHECK(app.sort_mode() == SortMode::Custom);
    CHECK(app.sort_reversed());
    CHECK(keys() == std::vector<std::string>{"gemini:a@example.com", "claude:", "orphan:"});
    app.toggle_sort_reversed();
    CHECK_FALSE(app.sort_reversed());
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com", "orphan:"});
    CHECK(app.prefs().custom_order.size() == 3);
    CHECK(app.prefs().list_layout());
    app.toggle_layout();
    CHECK(app.prefs().layout == "cards");
    app.set_theme("light");
    CHECK(app.prefs().theme == "light");
    // The unavailable orphan sits at the bottom, or leaves.
    app.set_hide_unavailable(true);
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com"});
    app.set_hide_unavailable(false);
    CHECK(keys().back() == "orphan:");
}

TEST_CASE("controller: servers switch the worker, a read-only link never writes, alerts notify once") {
    WorkerLink link;
    Controller app(link, std::nullopt);
    std::vector<std::string> shown;
    app.notifier = [&](const std::string& t) { shown.push_back(t); };
    app.init_servers(BaseUrl{"http://127.0.0.1:8787", "127.0.0.1", 8787}, true);
    CHECK(link.commands->drain().empty());  // this computer: nothing to switch

    app.save_server(Server{"s-1", "Office", "http://192.168.0.99:8787", "3QZ7K9M2D4X8V1R6T0N5B2C7HF", std::nullopt, "read", {}, {}, ""});
    auto cmds = link.commands->drain();
    REQUIRE(cmds.size() == 1);
    const auto* t = std::get_if<cmd::SetTarget>(&cmds[0]);
    REQUIRE(t);
    CHECK(t->base.host == "192.168.0.99");
    CHECK(t->key == std::optional<std::string>("3QZ7K9M2D4X8V1R6T0N5B2C7HF"));
    CHECK(app.prefs().active_alias() == "Office");
    CHECK(app.read_only());
    CHECK_FALSE(app.send(cmd::PutSettings{Json{{"refresh_seconds", 60}}}));
    CHECK(app.notice().starts_with("Read-only link: change this on Office"));
    CHECK(app.access() == nullptr);  // remote access settings are this computer's only

    link.events->push(ev::Remote{std::nullopt, std::string("key_invalid")});
    app.drain_events();
    CHECK(app.remote_problem() == std::optional<std::string>("key_invalid"));
    CHECK(app.server_rows()[1].state == ServerRow::State::KeyProblem);
    link.events->push(ev::Remote{std::string("admin"), std::nullopt});
    link.events->push(ev::Snapshot{std::make_shared<const DashboardResponse>(*parse_dashboard(test::kFixture))});
    app.drain_events();
    CHECK_FALSE(app.read_only());
    CHECK(app.prefs().servers[0].role == "admin");
    CHECK_FALSE(app.remote_problem());
    const auto alerts = app.snapshot()->alerts.size();
    CHECK(shown.size() == alerts);
    if (!shown.empty()) CHECK(shown[0].starts_with("Office: "));
    link.events->push(ev::Snapshot{std::make_shared<const DashboardResponse>(*parse_dashboard(test::kFixture))});
    app.drain_events();
    CHECK(shown.size() == alerts);  // the same alerts don't notify twice

    app.remove_server("s-1");
    cmds = link.commands->drain();
    REQUIRE_FALSE(cmds.empty());
    const auto* back = std::get_if<cmd::SetTarget>(&cmds.back());
    REQUIRE(back);
    CHECK_FALSE(back->key);
    CHECK(app.server_rows().size() == 1);
}
