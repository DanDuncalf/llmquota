// Adding and editing a remote server: checking its link against the server,
// and the rules the Add server dialog shows (as in rust/egui/src/servers_ui.rs).
#pragma once

#include <optional>
#include <string>
#include <string_view>

#include "core/link.hpp"
#include "core/prefs.hpp"

namespace lq {

inline constexpr const char* kAdminWarning =
    "Anyone with the admin link can change refresh rates, alert settings, card aliases, card links and which cards "
    "show on this server, for every device that uses it. Faster refresh rates make more requests to your providers "
    "and can run into their rate limits. Share it only with devices you control.";

struct LinkCheck {
    enum class Kind { Ok, Refused, Unreachable } kind = Kind::Unreachable;
    std::string text;  // the role for Ok, else what to show
};

// Asks the server who this key is (GET /api/access with the key). Blocks for
// up to a few seconds: run it off the UI thread.
LinkCheck check_link(const Link& link);

// A host a link may cross the internet to, unencrypted (a public address).
bool is_public_host(std::string_view host);
bool is_this_computer(std::string_view host);

// The server to save from the dialog: the edited one (or the one already at
// that address) updated, else a new one. An empty alias keeps the old alias,
// then the link's name, then the host.
Server server_from_link(const UiPrefs& prefs, const std::optional<std::string>& editing, std::string_view alias,
                        const Link& link, std::string role);

}  // namespace lq
