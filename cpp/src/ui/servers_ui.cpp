// Several servers in the window: the Add/Edit server dialog, the confirm
// dialogs (reset a key, remove a server), the banner shown when a server
// refuses this computer, and the switcher beside the title.

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <chrono>
#include <format>
#include <future>
#include <thread>

#include <imgui.h>
#include <imgui_stdlib.h>

#include "core/https.hpp"
#include "core/link.hpp"
#include "core/servers.hpp"
#include "ui/app.hpp"
#include "ui/menus.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {

constexpr float kDialogWidth = 300.0f;

// Dialogs open under the title bar, inside the window: the small list grows
// to fit them, which a centered dialog would chase.
bool begin_dialog(const char* id, bool& opened) {
    if (!opened) {
        ImGui::OpenPopup(id);
        opened = true;
    }
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    const float w = std::min(kDialogWidth, vp->WorkSize.x - 16.0f);
    ImGui::SetNextWindowPos(ImVec2(vp->WorkPos.x + (vp->WorkSize.x - w) * 0.5f, vp->WorkPos.y + 40.0f));
    ImGui::SetNextWindowSize(ImVec2(w, 0.0f));
    return ImGui::BeginPopupModal(id, nullptr, ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoSavedSettings);
}

std::string confirm_reset_title(const std::string& role) {
    return std::format("Reset the {} key?", role == "read" ? "read-only" : "admin");
}
std::string confirm_reset_body(const std::string& role) {
    const bool read = role == "read";
    return std::format("Every device using the {} link will be disconnected until you give it the new one. Devices "
                       "using the {} link, and this computer, keep working. This can't be undone.",
                       read ? "read-only" : "admin", read ? "admin" : "read-only");
}

// The clipboard, when it holds a link: the Add dialog starts with it.
std::string clipboard_link() {
    const char* c = ImGui::GetClipboardText();
    if (!c) return {};
    std::string s(c);
    if (s.size() > 512 || !parse_link(s).link) return {};
    return s;
}

}  // namespace

std::string App::window_title() const {
    const Server* s = c_.prefs().active();
    return s ? "LLMQuota \xC2\xB7 " + s->alias : std::string("LLMQuota");
}

void App::card_menu_action(CardMenuAction a) {
    if (auto* cmd = std::get_if<Command>(&a)) c_.send(std::move(*cmd));
    else if (auto* v = std::get_if<act::CardView>(&a)) c_.set_graph_view(v->provider, v->seconds);
}

void App::server_action(SettingsAction a) {
    const auto find = [&](const std::string& id) -> const Server* {
        for (const Server& s : c_.prefs().servers)
            if (s.id == id) return &s;
        return nullptr;
    };
    if (auto* sw = std::get_if<act::SwitchServer>(&a)) {
        c_.switch_server(sw->id);
        hover_.reset();
    } else if (std::holds_alternative<act::AddServer>(a)) {
        ServerDialog d;
        d.link = clipboard_link();
        if (auto l = parse_link(d.link).link) d.alias = l->name.value_or("");
        dialog_ = std::move(d);
    } else if (auto* e = std::get_if<act::EditServer>(&a)) {
        if (const Server* s = find(e->id)) dialog_ = ServerDialog{s->id, s->alias, s->link(), std::nullopt, std::nullopt, false};
    } else if (auto* r = std::get_if<act::RemoveServer>(&a)) {
        if (const Server* s = find(r->id))
            confirm_ = Confirm{"Remove " + s->alias + "?", "This computer forgets its link and key. You can add it again from its link.",
                               "Remove", Confirm::Kind::RemoveServer, s->id, false};
    } else if (auto* cp = std::get_if<act::CopyServerLink>(&a)) {
        if (const Server* s = find(cp->id)) {
            ImGui::SetClipboardText(s->link().c_str());
            c_.set_notice("Copied the link for " + s->alias + ".");
        }
    } else if (auto* t = std::get_if<act::CopyText>(&a)) {
        ImGui::SetClipboardText(t->text.c_str());
        c_.set_notice("Copied the link.");
    } else if (std::holds_alternative<act::OpenServers>(a)) {
        panel_ = SidePanel::Servers, panel_opened_ = false;
    } else if (std::holds_alternative<act::OpenRemoteAccess>(a)) {
        panel_ = SidePanel::RemoteAccess, panel_opened_ = false;
    } else if (std::holds_alternative<act::ToggleShowLinks>(a)) {
        show_links_ = !show_links_;
    } else if (auto* lan = std::get_if<act::SetLan>(&a)) {
        c_.set_lan(lan->on);
    } else if (auto* rk = std::get_if<act::ResetKey>(&a)) {
        confirm_ = Confirm{confirm_reset_title(rk->role), confirm_reset_body(rk->role), "Reset key", Confirm::Kind::ResetKey, rk->role, false};
    } else if (auto* tls = std::get_if<act::SetTls>(&a)) {
        const char* scheme = tls->on ? "https://" : "http://";
        confirm_ = Confirm{tls->on ? "Turn on HTTPS?" : "Turn off HTTPS?",
                           std::string("Every other device will need the new links, which start with ") + scheme + ". The keys don't change.",
                           tls->on ? "Turn on" : "Turn off", Confirm::Kind::SetTls, tls->on ? "on" : "off", false};
    }
}

void App::dialogs() {
    push_dialog_style();
    dialogs_inner();
    pop_dialog_style();
}

void App::dialogs_inner() {
    // The daemon rolled off a port another program holds: keep the new port
    // (OK) or type another, which restarts the daemon on it.
    if (const auto& pp = c_.port_prompt(); pp && !dialog_ && !confirm_ && panel_ == SidePanel::None) {
        const auto [wanted, port] = *pp;
        if (!port_opened_) std::snprintf(port_text_.data(), port_text_.size(), "%u", static_cast<unsigned>(port));
        if (begin_dialog("Port in use###port", port_opened_)) {
            ImGui::PushTextWrapPos(0.0f);
            text(std::format("Another program is using port {}, so llmquota is using port {}. It will keep this port from now on, so "
                             "links you share keep working. You can change it here.",
                             wanted, port),
                 12.0f, col::zinc300);
            ImGui::PopTextWrapPos();
            vspace(6.0f);
            text("Port", 12.0f, col::zinc400);
            ImGui::SameLine(0, 8);
            char* end = nullptr;
            const long n = std::strtol(port_text_.data(), &end, 10);
            const bool valid = end && *end == '\0' && n >= 1024 && n <= 65535;
            if (!valid) ImGui::PushStyleColor(ImGuiCol_Text, col::red500.vec4());
            ImGui::SetNextItemWidth(80.0f);
            if (ImGui::IsWindowAppearing()) ImGui::SetKeyboardFocusHere();
            bool ok = ImGui::InputText("##port", port_text_.data(), port_text_.size(),
                                       ImGuiInputTextFlags_CharsDecimal | ImGuiInputTextFlags_EnterReturnsTrue);
            if (!valid) ImGui::PopStyleColor();
            vspace(8.0f);
            ImGui::BeginDisabled(!valid);
            ok |= ImGui::Button("OK");
            ImGui::EndDisabled();
            if (ok && valid) {
                ImGui::CloseCurrentPopup();
                port_opened_ = false;
                c_.set_port(static_cast<std::uint16_t>(n));
            }
            ImGui::EndPopup();
        }
    }
    const bool sub = dialog_.has_value() || confirm_.has_value();
    if (panel_ != SidePanel::None && !sub) {
        const bool servers = panel_ == SidePanel::Servers;
        std::optional<SettingsAction> picked;
        bool close = false;
        if (begin_dialog(servers ? "Servers###panel" : "Remote access###panel", panel_opened_)) {
            const float w = ImGui::GetContentRegionAvail().x;
            if (servers) {
                picked = servers_list(c_.server_rows(), w);
            } else if (c_.prefs().active() || !c_.has_local()) {
                close = true;  // only for this computer's server
            } else if (const Json* acc = c_.access()) {
                picked = remote_access_body(*acc, show_links_, w);
            } else {
                text("Loading\xE2\x80\xA6", 12.0f, col::zinc400);
                request_frame_after(0.2);
            }
            vspace(8.0f);
            ImGui::SetCursorPosX(ImGui::GetCursorPosX() + std::max(0.0f, w - 56.0f));
            if (ImGui::Button("OK", ImVec2(56.0f, 0)) || ImGui::IsKeyPressed(ImGuiKey_Escape)) close = true;
            if (close) ImGui::CloseCurrentPopup();
            ImGui::EndPopup();
        } else if (panel_opened_) {
            close = true;
        }
        if (close) panel_ = SidePanel::None;
        if (picked) server_action(std::move(*picked));
    }
    if (sub) panel_opened_ = false;  // reopened once the box above it closes
    if (dialog_) {
        ServerDialog& d = *dialog_;
        if (d.pending && d.pending->wait_for(std::chrono::seconds(0)) == std::future_status::ready) {
            d.result = d.pending->get();
            d.pending.reset();
        }
        if (d.pending) request_frame_after(0.1);
        const char* title = d.editing ? "Edit server###server_dialog" : "Add server###server_dialog";
        std::optional<Server> save;
        bool close = false;
        if (begin_dialog(title, d.opened)) {
            const float w = ImGui::GetContentRegionAvail().x;
            text("Alias", 12.0f, col::zinc300);
            ImGui::SetNextItemWidth(w);
            ImGui::InputTextWithHint("##alias", "Office", &d.alias);
            vspace(6.0f);
            text("Link", 12.0f, col::zinc300);
            if (ImGui::InputTextMultiline("##link", &d.link, ImVec2(w, 44.0f), ImGuiInputTextFlags_WordWrap)) d.result.reset();
            if (d.link.empty()) {
                const ImVec2 hint = ImGui::GetItemRectMin();
                ImGui::GetWindowDrawList()->AddText(ImVec2(hint.x + 6, hint.y + 4), col::zinc600.u32(), "http://192.168.0.99:8787/#key=...");
            }
            const LinkResult parsed = parse_link(d.link);
            bool ok_to_add = false;
            const auto trimmed_empty = d.link.find_first_not_of(" \t\r\n") == std::string::npos;
            if (trimmed_empty) {
            } else if (!parsed.link) {
                text_wrapped(link_error_message(parsed.error), 11.0f, col::red300);
            } else if (is_this_computer(parsed.link->host)) {
                text_wrapped("That's this computer. Choose This computer in the server list instead.", 11.0f, col::zinc400);
            } else {
                const Link& l = *parsed.link;
                ok_to_add = true;
                const Server* dup = nullptr;
                for (const Server& s : c_.prefs().servers)
                    if (s.url == l.base_url() && (!d.editing || s.id != *d.editing)) dup = &s;
                text_wrapped(dup ? "Already in your list as " + dup->alias + ". Saving updates its key." : std::string("Looks good"), 11.0f,
                             col::zinc400);
                if (l.https && !https_supported()) {
                    ok_to_add = false;
                    text_wrapped("This build can't open https:// links (it was built without OpenSSL).", 11.0f, col::zinc400);
                } else if (!l.https && is_public_host(l.host)) {
                    text_wrapped("This connection isn't encrypted. Use it only on networks you trust, or turn on HTTPS on that "
                                 "server, or connect through Tailscale, WireGuard or an SSH tunnel.",
                                 11.0f, col::amber400);
                }
            }
            vspace(8.0f);
            bool buttons_done = false;
            if (d.result && parsed.link) {
                const LinkCheck& r = *d.result;
                if (r.kind == LinkCheck::Kind::Ok && r.text == "admin") {
                    text_wrapped(std::string("This is an admin link. ") + kAdminWarning, 11.0f, col::amber400);
                    vspace(6.0f);
                    if (ImGui::Button("Cancel")) close = true;
                    ImGui::SameLine();
                    if (ImGui::Button("Add as admin")) save = server_from_link(c_.prefs(), d.editing, d.alias, *parsed.link, "admin");
                    buttons_done = true;
                } else if (r.kind == LinkCheck::Kind::Ok) {
                    save = server_from_link(c_.prefs(), d.editing, d.alias, *parsed.link, r.text);
                    buttons_done = true;
                } else if (r.kind == LinkCheck::Kind::Refused) {
                    text_wrapped(r.text, 11.0f, col::red300);
                } else {
                    text_wrapped(r.text, 11.0f, col::zinc400);
                    if (ImGui::Button("Save anyway")) save = server_from_link(c_.prefs(), d.editing, d.alias, *parsed.link, "");
                }
            } else if (d.result && !d.result->text.empty() && d.result->kind == LinkCheck::Kind::Refused) {
                text_wrapped(d.result->text, 11.0f, col::red300);
            }
            if (!buttons_done) {
                vspace(4.0f);
                if (ImGui::Button("Cancel")) close = true;
                ImGui::SameLine();
                const bool checking = d.pending.has_value();
                ImGui::BeginDisabled(!ok_to_add || checking);
                if (ImGui::Button(checking ? "Checking\xE2\x80\xA6" : d.editing ? "Save" : "Add") && parsed.link) {
                    d.result.reset();
                    d.pending = std::async(std::launch::async, [l = *parsed.link] { return check_link(l); });
                }
                ImGui::EndDisabled();
            }
            if (ImGui::IsKeyPressed(ImGuiKey_Escape)) close = true;
            if (close || save) ImGui::CloseCurrentPopup();
            ImGui::EndPopup();
        } else if (d.opened) {
            close = true;  // closed some other way
        }
        if (save) {
            logos_.erase(save->id);  // its key may have changed
            dialog_.reset();
            c_.save_server(std::move(*save));
            hover_.reset();
        } else if (close) {
            // A check still running finishes on its own: its future is dropped
            // only once it is done.
            if (dialog_->pending) std::thread([f = std::move(*dialog_->pending)]() mutable { f.wait(); }).detach();
            dialog_.reset();
        }
    }
    if (confirm_) {
        Confirm& cf = *confirm_;
        std::optional<bool> answer;
        if (begin_dialog((cf.title + "###confirm").c_str(), cf.opened)) {
            text_wrapped(cf.body, 12.0f, col::zinc300);
            vspace(10.0f);
            if (ImGui::Button("Cancel") || ImGui::IsKeyPressed(ImGuiKey_Escape)) answer = false;
            ImGui::SameLine();
            ImGui::PushStyleColor(ImGuiCol_Text, col::red300.vec4());
            if (ImGui::Button(cf.yes.c_str())) answer = true;
            ImGui::PopStyleColor();
            if (answer) ImGui::CloseCurrentPopup();
            ImGui::EndPopup();
        } else if (cf.opened) {
            answer = false;
        }
        if (answer) {
            const Confirm done = std::move(cf);
            confirm_.reset();
            if (*answer && done.kind == Confirm::Kind::ResetKey)
                c_.reset_key(done.arg);
            else if (*answer && done.kind == Confirm::Kind::SetTls)
                c_.set_tls(done.arg == "on");
            else if (*answer)
                c_.remove_server(done.arg);
        }
    }
}

void App::server_banner(float content_w) {
    const auto& code = c_.remote_problem();
    if (!code) return;
    const std::string alias = c_.prefs().active_alias();
    vspace(8);
    bool paste = false, retry = false;
    {
        Panel p(content_w, col::red500.with_alpha(26), col::red500.with_alpha(102), 10.0f, ImVec2(10, 10));
        text_wrapped(key_problem_message(*code, alias), 12.0f, col::red300);
        vspace(6);
        if (*code != "lan_off") {
            paste = text_button("paste_link", "Paste new link", false, true, 6, ImVec2(10, 4), "Edit this server and paste the link it gives you now");
            ImGui::SameLine(0, 6);
        }
        retry = text_button("retry_server", "Retry", false, true, 6, ImVec2(10, 4), "Try this server again now");
    }
    if (paste)
        if (const Server* s = c_.prefs().active())
            dialog_ = ServerDialog{s->id, s->alias, clipboard_link(), std::nullopt, std::nullopt, false};
    if (retry) c_.retry();
}

float App::switcher(ImVec2 pos) {
    const std::vector<ServerRow> rows = c_.server_rows();
    if (rows.size() < 2) return 0.0f;
    std::string current = c_.prefs().active_alias();
    if (current.size() > 18) current = current.substr(0, 17) + "\xE2\x80\xA6";
    const bool admin = c_.role() && *c_.role() == "admin";
    const std::string label = current + (admin ? " \xC2\xB7 Admin" : c_.read_only() ? " \xC2\xB7 Read-only" : "") + " \xE2\x96\xBE";
    const ImVec2 size = text_size(label, 11.5f);
    ImGui::SetCursorScreenPos(ImVec2(pos.x, pos.y + 4));
    const bool clicked = ImGui::InvisibleButton("##switcher", ImVec2(size.x + 12, 20));
    hand_cursor();
    tooltip("Show another server");
    const Color fg = ImGui::IsItemHovered() ? col::zinc100 : col::zinc300;
    ImGui::GetWindowDrawList()->AddRectFilled(ImGui::GetItemRectMin(), ImGui::GetItemRectMax(),
                                              (ImGui::IsItemHovered() ? col::surface700 : col::surface850).u32(), 5.0f);
    draw_text(ImGui::GetWindowDrawList(), ImVec2(pos.x + 6, pos.y + 4 + (20 - size.y) / 2), label, 11.5f, fg);
    if (clicked) ImGui::OpenPopup("switcher_menu");
    std::optional<SettingsAction> pick;
    if (ImGui::BeginPopup("switcher_menu")) {
        for (const ServerRow& row : rows) {
            ImGui::PushID(row.id.empty() ? "local" : row.id.c_str());
            ImGui::PushStyleColor(ImGuiCol_Text, server_dot(row.state).vec4());
            ImGui::TextUnformatted("\xE2\x97\x8F");
            ImGui::PopStyleColor();
            ImGui::SameLine();
            if (ImGui::MenuItem(row.alias.c_str(), nullptr, row.active) && !row.active) pick = act::SwitchServer{row.id};
            ImGui::PopID();
        }
        ImGui::Separator();
        if (ImGui::MenuItem("Add server\xE2\x80\xA6")) pick = act::AddServer{};
        ImGui::EndPopup();
    }
    if (pick) server_action(std::move(*pick));
    return size.x + 12 + 8;
}

}  // namespace lq::ui
