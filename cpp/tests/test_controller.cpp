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
    app.move_card("orphan:", "claude:");
    CHECK(app.sort_mode() == SortMode::Custom);
    CHECK(keys() == std::vector<std::string>{"orphan:", "claude:", "gemini:a@example.com"});
    app.set_sort_mode(SortMode::Alpha);
    CHECK(keys() == std::vector<std::string>{"claude:", "gemini:a@example.com", "orphan:"});
    CHECK(app.prefs().custom_order.size() == 3);
    app.toggle_density();
    CHECK(app.prefs().compact);
}
